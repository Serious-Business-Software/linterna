import init, { start, set_captions } from "./linterna_web.js";

const $ = (id) => document.getElementById(id);
let started = false;

function fail(e) {
  $("fallback").textContent = "This browser cannot run the scene. It needs WebGPU or WebGL2. (" + e + ")";
  $("fallback").hidden = false;
}

// Captions are on unless the page has a box and it is unticked; the embed has none.
function captions() {
  const box = $("captions");
  set_captions(box ? box.checked : true);
}

// The module and its sounds load only when Play is pressed. The press also lets the page play sound.
async function begin() {
  if (started) return;
  started = true;
  $("play").disabled = true;
  $("play").textContent = "Loading...";
  try {
    await init();
    start("game", "teatime", 1, []);
    captions();
  } catch (e) {
    fail(e);
    return;
  }
  $("picker").hidden = true;
  $("game").focus();
  $("focus").hidden = document.activeElement === $("game");
}

$("play").addEventListener("click", begin);
if ($("captions")) {
  $("captions").addEventListener("change", () => {
    if (started) captions();
    $("game").focus();
  });
}
$("focus").addEventListener("click", () => {
  $("focus").hidden = true;
  $("game").focus();
});
$("game").addEventListener("focus", () => {
  $("focus").hidden = true;
});
$("game").addEventListener("blur", () => {
  if (started) {
    $("focus").textContent = "Click to keep watching";
    $("focus").hidden = false;
  }
});
