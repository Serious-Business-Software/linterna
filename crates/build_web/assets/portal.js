// Passes on to {SITE} what the game's player says of itself (web::playing): that it has loaded, and when play starts
// and stops. It never holds the game up: without the site's own script, which a blocker may stop, it does nothing.
(() => {
  const sites = {
    // https://developers.poki.com/guide/sdk-html5
    poki: {
      script: "https://game-cdn.poki.com/scripts/v2/poki-sdk.js",
      // The game goes on when this fails, and still reports.
      init: () => window.PokiSDK.init().catch(() => {}).then(() => true),
      loading() {},
      loaded: () => window.PokiSDK.gameLoadingFinished(),
      start: () => window.PokiSDK.gameplayStart(),
      stop: () => window.PokiSDK.gameplayStop(),
      awayStops: true,
    },
    // https://docs.crazygames.com/sdk/game/
    crazygames: {
      script: "https://sdk.crazygames.com/crazygames-sdk-v3.js",
      // Anywhere else every call throws.
      init: () => window.CrazyGames.SDK.init()
        .then(() => ["crazygames", "local"].includes(window.CrazyGames.SDK.environment)),
      loading: () => window.CrazyGames.SDK.game.loadingStart(),
      loaded: () => window.CrazyGames.SDK.game.loadingStop(),
      start: () => window.CrazyGames.SDK.game.gameplayStart(),
      stop: () => window.CrazyGames.SDK.game.gameplayStop(),
      // The site sees for itself when a player leaves the game, and asks not to be told.
      awayStops: false,
    },
  };
  const site = sites["{SITE}"];
  // How things are, and what the site has heard once it listens.
  const is = { loaded: false, playing: false };
  const said = { loaded: false, playing: false };
  let listening = false;
  const say = (what) => {
    try {
      Promise.resolve(what()).catch(() => {});
    } catch {
      // The game does not depend on the site.
    }
  };
  const update = () => {
    if (!listening) return;
    if (is.loaded && !said.loaded) {
      said.loaded = true;
      say(site.loaded);
    }
    if (is.playing !== said.playing) {
      said.playing = is.playing;
      say(is.playing ? site.start : site.stop);
    }
  };
  const hear = (event, change) => window.addEventListener(event, () => {
    Object.assign(is, change);
    update();
  });
  hear("linterna:loaded", { loaded: true });
  hear("linterna:playing", { loaded: true, playing: true });
  hear("linterna:paused", { playing: false });
  if (site.awayStops) hear("linterna:away", { playing: false });

  const script = document.createElement("script");
  script.src = site.script;
  script.async = true;
  script.onload = async () => {
    try {
      listening = await site.init();
    } catch {
      return;
    }
    if (!listening) return;
    if (!is.loaded) say(site.loading);
    update();
  };
  document.head.append(script);
})();
