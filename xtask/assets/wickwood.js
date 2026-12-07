import init, { start } from "./linterna_web.js";

const $ = (id) => document.getElementById(id);
let started = false;

function fail(e) {
  $("fallback").textContent = "This browser cannot run the game. It needs WebGPU or WebGL2. (" + e + ")";
  $("fallback").hidden = false;
}

// The module and its sounds load only when Play is pressed. The press also lets the page play sound.
async function begin() {
  if (started) return;
  started = true;
  $("play").disabled = true;
  $("play").textContent = "Loading...";
  try {
    await init();
    start("game", "wickwood", 1, []);
  } catch (e) {
    fail(e);
    return;
  }
  $("picker").hidden = true;
  $("game").focus();
  $("focus").hidden = document.activeElement === $("game");
}

$("play").addEventListener("click", begin);
$("focus").addEventListener("click", () => {
  $("focus").hidden = true;
  $("game").focus();
});
$("game").addEventListener("focus", () => {
  $("focus").hidden = true;
});
$("game").addEventListener("blur", () => {
  if (started) {
    $("focus").textContent = "Click to keep playing";
    $("focus").hidden = false;
  }
});
