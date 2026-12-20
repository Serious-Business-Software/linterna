;; The flanker: every two seconds (120 ticks, starting at tick 60) it asks Dodge to spawn one more chaser on the
;; side the player is farthest from, level with the player. Build with `linterna pack build`, or any WAT compiler.
(module
  (import "fact" "survived" (func $survived (result i64)))
  (import "fact" "player_x" (func $player_x (result i64)))
  (import "fact" "player_y" (func $player_y (result i64)))
  (import "command" "spawn" (func $spawn (param i64 i64)))
  (func (export "on_tick")
    (if (i64.ne (i64.rem_u (call $survived) (i64.const 120)) (i64.const 60))
      (then (return)))
    ;; Side 2 is the right edge and 3 the left: the one away from the player.
    (call $spawn
      (select (i64.const 3) (i64.const 2) (i64.gt_s (call $player_x) (i64.const 0)))
      (call $player_y))))
