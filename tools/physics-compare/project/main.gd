extends Node
var varied := false
var shuffled := false
var dim: int
var count: int
var bodies: Array[RID] = []
var shape: RID
var frame := 0
var last := 0
var times: Array[int] = []
func _ready():
 var args := OS.get_cmdline_user_args()
 if args[0] == "dynamic":
  set_physics_process(false)
  add_child(preload("res://dynamic.gd").new())
  return
 varied = args.has("varied")
 shuffled = args.has("shuffled")
 dim = int(args[0])
 count = int(args[1])
 if dim == 2:
  shape = PhysicsServer2D.rectangle_shape_create()
  PhysicsServer2D.shape_set_data(shape, Vector2.ONE)
  for i in count:
   var b := PhysicsServer2D.body_create()
   bodies.append(b)
   PhysicsServer2D.body_set_space(b, get_viewport().world_2d.space)
   PhysicsServer2D.body_set_mode(b, PhysicsServer2D.BODY_MODE_RIGID)
   PhysicsServer2D.body_add_shape(b,shape)
   PhysicsServer2D.body_set_param(b,PhysicsServer2D.BODY_PARAM_GRAVITY_SCALE,0.0)
   PhysicsServer2D.body_set_param(b,PhysicsServer2D.BODY_PARAM_LINEAR_DAMP_MODE,PhysicsServer2D.BODY_DAMP_MODE_REPLACE)
   PhysicsServer2D.body_set_param(b,PhysicsServer2D.BODY_PARAM_LINEAR_DAMP,0.0)
   PhysicsServer2D.body_set_state(b,PhysicsServer2D.BODY_STATE_CAN_SLEEP,false)
   PhysicsServer2D.body_set_state(b,PhysicsServer2D.BODY_STATE_TRANSFORM,Transform2D(0,Vector2(i%64*3,i/64*3+5)))
   PhysicsServer2D.body_set_state(b,PhysicsServer2D.BODY_STATE_LINEAR_VELOCITY,Vector2.RIGHT * (0.875 if varied and i%2 else 1.0))
 else:
  shape = PhysicsServer3D.box_shape_create()
  PhysicsServer3D.shape_set_data(shape,Vector3.ONE)
  for i in count:
   var slot: int = (73*i)%count if shuffled else i
   var b := PhysicsServer3D.body_create()
   bodies.append(b)
   PhysicsServer3D.body_set_space(b,get_viewport().world_3d.space)
   PhysicsServer3D.body_set_mode(b,PhysicsServer3D.BODY_MODE_RIGID)
   PhysicsServer3D.body_add_shape(b,shape)
   PhysicsServer3D.body_set_param(b,PhysicsServer3D.BODY_PARAM_GRAVITY_SCALE,0.0)
   PhysicsServer3D.body_set_param(b,PhysicsServer3D.BODY_PARAM_LINEAR_DAMP_MODE,PhysicsServer3D.BODY_DAMP_MODE_REPLACE)
   PhysicsServer3D.body_set_param(b,PhysicsServer3D.BODY_PARAM_LINEAR_DAMP,60.0/256.0)
   PhysicsServer3D.body_set_state(b,PhysicsServer3D.BODY_STATE_CAN_SLEEP,false)
   PhysicsServer3D.body_set_state(b,PhysicsServer3D.BODY_STATE_TRANSFORM,Transform3D(Basis.IDENTITY,Vector3(slot%64*8,0,slot/64*8)))
   PhysicsServer3D.body_set_state(b,PhysicsServer3D.BODY_STATE_LINEAR_VELOCITY,Vector3.RIGHT)
func _physics_process(_delta):
 var now := Time.get_ticks_usec()
 if frame > 30: times.append((now-last)*1000)
 last = now
 frame += 1
 if times.size() == 120:
  for t in times: print("TIME ",t)
  if count:
   if dim == 2: print("POS ",PhysicsServer2D.body_get_state(bodies[0],PhysicsServer2D.BODY_STATE_TRANSFORM).origin.x)
   else: print("POS ",PhysicsServer3D.body_get_state(bodies[0],PhysicsServer3D.BODY_STATE_TRANSFORM).origin.x)
  for i in count:
   var x: float
   if dim == 2:
    x = PhysicsServer2D.body_get_state(bodies[i],PhysicsServer2D.BODY_STATE_TRANSFORM).origin.x - (i%64)*3
   else:
    var slot: int = (73*i)%count if shuffled else i
    x = PhysicsServer3D.body_get_state(bodies[i],PhysicsServer3D.BODY_STATE_TRANSFORM).origin.x - (slot%64)*8
   if dim == 2 and varied and i%2: x /= 0.875
   if abs(x - (2.5 if dim == 2 else 1.886)) > 0.005:
    print("ERROR motion ",i," ",x)
  for b in bodies:
   if dim == 2: PhysicsServer2D.free_rid(b)
   else: PhysicsServer3D.free_rid(b)
  if dim == 2: PhysicsServer2D.free_rid(shape)
  else: PhysicsServer3D.free_rid(shape)
  get_tree().quit()
