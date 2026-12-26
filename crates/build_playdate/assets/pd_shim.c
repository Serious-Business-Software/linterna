#include "pd_api.h"
#include <stdint.h>
#include <string.h>

extern int32_t linterna_pd_init(void);
extern uint32_t linterna_pd_fps(void);
extern int32_t linterna_pd_wants_motion(void);
extern int32_t linterna_pd_update(
    uint32_t buttons, float crank_deg, float crank_delta, int32_t crank_docked,
    int32_t has_accel, float ax, float ay, float az, uint64_t dt_us, uint8_t* lcd_out
);
extern void linterna_pd_shutdown(void);

static int32_t g_wants_motion = 0;

static int linterna_update_cb(void* userdata) {
    PlaydateAPI* pd = (PlaydateAPI*)userdata;
    if (pd == NULL) {
        return 0;
    }

    PDButtons current = 0;
    pd->system->getButtonState(&current, NULL, NULL);
    float crank_deg = pd->system->getCrankAngle();
    float crank_delta = pd->system->getCrankChange();
    int32_t crank_docked = pd->system->isCrankDocked() ? 1 : 0;

    float ax = 0.0f, ay = 0.0f, az = 0.0f;
    if (g_wants_motion) {
        pd->system->getAccelerometer(&ax, &ay, &az);
    }

    float elapsed = pd->system->getElapsedTime();
    pd->system->resetElapsedTime();
    if (elapsed < 0.0f) {
        elapsed = 0.0f;
    } else if (elapsed > 1.0f) {
        elapsed = 1.0f;
    }
    uint64_t dt_us = (uint64_t)(elapsed * 1000000.0f);

    uint8_t* frame = pd->graphics->getFrame();
    if (frame == NULL) {
        return 0;
    }

    if (linterna_pd_update(
            (uint32_t)current, crank_deg, crank_delta, crank_docked,
            g_wants_motion, ax, ay, az, dt_us, frame) != 0) {
        return 0;
    }

    pd->graphics->markUpdatedRows(0, 239);
    return 1;
}

#ifdef _WINDLL
__declspec(dllexport)
#endif
int eventHandler(PlaydateAPI* pd, PDSystemEvent event, uint32_t arg) {
    (void)arg;
    if (pd == NULL) {
        return 1;
    }
    if (event == kEventInit) {
        if (linterna_pd_init() != 0) {
            pd->system->error("Linterna Playdate init failed");
            return 1;
        }
        g_wants_motion = linterna_pd_wants_motion() ? 1 : 0;
        if (g_wants_motion) {
            pd->system->setPeripheralsEnabled(kAccelerometer);
        }
        pd->display->setRefreshRate((float)linterna_pd_fps());
        pd->system->resetElapsedTime();
        pd->system->setUpdateCallback(linterna_update_cb, pd);
    } else if (event == kEventTerminate) {
        linterna_pd_shutdown();
        g_wants_motion = 0;
    }
    return 0;
}
