### Fixed

- A STEP model of several solids can be previewed: it was refused with "The STEP model has
  2 bodies; import the fluid region on its own" (#163). Its bodies are read from the
  model file, one per solid, so bodies that touch, such as a fluid region and the solid
  around it, are separate Geometry pieces (#39). External flow is not refused for several
  bodies. Internal flow meshes one fluid body: until the fluid body can be chosen,
  creating the case, Generate mesh and Solve are refused with a message naming the bodies
  ("The model has 2 bodies (Body 1, Body 2): …"), not a late mesher error. Hidden bodies,
  materials and initial conditions saved with the earlier numbering are shown again or
  cleared (one command, so Undo puts them back), with a note, rather than re-mapped; a
  preview stored before keeps its numbering.
