extends Node

const COUNT := 1024
var mode: String
var bodies: Array[RID] = []
var box: RID
var platform: RID
var frame := 0
var last := 0
var times: Array[int] = []
var min_pairs := 2147483647

func spawn(i: int) -> RID:
    var floor_body := i >= COUNT
    var b := PhysicsServer2D.body_create()
    PhysicsServer2D.body_set_space(b, get_viewport().world_2d.space)
    PhysicsServer2D.body_set_mode(b, PhysicsServer2D.BODY_MODE_STATIC if floor_body else PhysicsServer2D.BODY_MODE_RIGID)
    PhysicsServer2D.body_add_shape(b, platform if floor_body else box)
    var xy := Vector2(126, (i-COUNT)*6+1.99) if floor_body else Vector2(i%64*4, i/64*6)
    PhysicsServer2D.body_set_state(b, PhysicsServer2D.BODY_STATE_TRANSFORM, Transform2D(0, xy))
    if not floor_body:
        PhysicsServer2D.body_set_param(b, PhysicsServer2D.BODY_PARAM_INERTIA, 1.0)
        PhysicsServer2D.body_set_param(b, PhysicsServer2D.BODY_PARAM_FRICTION, 0.0)
        PhysicsServer2D.body_set_param(b, PhysicsServer2D.BODY_PARAM_GRAVITY_SCALE, 1.0 if mode in ["contacts","gravity","slide"] else 0.0)
        PhysicsServer2D.body_set_param(b, PhysicsServer2D.BODY_PARAM_LINEAR_DAMP_MODE, PhysicsServer2D.BODY_DAMP_MODE_REPLACE)
        PhysicsServer2D.body_set_param(b, PhysicsServer2D.BODY_PARAM_LINEAR_DAMP, 0.0)
        PhysicsServer2D.body_set_param(b, PhysicsServer2D.BODY_PARAM_ANGULAR_DAMP_MODE, PhysicsServer2D.BODY_DAMP_MODE_REPLACE)
        PhysicsServer2D.body_set_param(b, PhysicsServer2D.BODY_PARAM_ANGULAR_DAMP, 0.0)
        PhysicsServer2D.body_set_state(b, PhysicsServer2D.BODY_STATE_CAN_SLEEP, false)
        if mode != "contacts":
            PhysicsServer2D.body_set_state(b, PhysicsServer2D.BODY_STATE_LINEAR_VELOCITY, Vector2.RIGHT * (0.25 if mode == "slide" else 1.0))
        if mode == "rotate":
            PhysicsServer2D.body_set_state(b, PhysicsServer2D.BODY_STATE_ANGULAR_VELOCITY, TAU/8)
    return b

func _ready():
    mode = OS.get_cmdline_user_args()[1]
    box = PhysicsServer2D.rectangle_shape_create()
    platform = PhysicsServer2D.rectangle_shape_create()
    PhysicsServer2D.shape_set_data(box, Vector2.ONE)
    PhysicsServer2D.shape_set_data(platform, Vector2(128,1))
    for i in COUNT + (16 if mode in ["contacts","slide"] else 0):
        bodies.append(spawn(i))

func _physics_process(_delta):
    var now := Time.get_ticks_usec()
    if frame > 1:
        times.append((now-last)*1000)
        if frame > 31:
            min_pairs = mini(min_pairs,PhysicsServer2D.get_process_info(PhysicsServer2D.INFO_COLLISION_PAIRS))
    if frame == 151:
        print("PAIRS ", min_pairs)
        for t in times: print("TIME ", t)
        for i in COUNT:
            var pose: Transform2D = PhysicsServer2D.body_get_state(bodies[i], PhysicsServer2D.BODY_STATE_TRANSFORM)
            var d := pose.origin - Vector2(i%64*4, i/64*6)
            var expected := 151.0/60
            if mode == "contacts": expected = 0
            if mode == "slide": expected /= 4.0
            if mode == "churn": expected = ((149+64-i/16)%64+1)/60.0
            if abs(d.x-expected)>0.005 or abs(d.y-(151.0*152*5/3600 if mode == "gravity" else 0.0))>0.1:
                print("ERROR position ",i," ",d)
            if mode == "rotate" and abs(pose.get_rotation()-TAU*151/480)>0.001:
                print("ERROR angle ",i)
        for b in bodies: PhysicsServer2D.free_rid(b)
        PhysicsServer2D.free_rid(box)
        PhysicsServer2D.free_rid(platform)
        get_tree().quit()
        return
    last = now
    if mode == "churn" and frame > 0:
        for j in 16:
            var slot := ((frame-1)*16+j)%COUNT
            PhysicsServer2D.free_rid(bodies[slot])
            bodies[slot] = spawn(slot)
    frame += 1
