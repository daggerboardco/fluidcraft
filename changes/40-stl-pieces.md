### Added

- An STL of several separate bodies lists each as a Geometry piece (#40): the model is
  split into connected shells (triangles that share an edge; touching at a point does not
  join) when every shell is closed (an open surface stays one piece), each a row "Body 1",
  "Body 2", … with its own eye, material and hidden state,
  saved and reopened per piece. A hidden shell is left out of the wireframe, and each
  shell is drawn in its material's colour. A study saved before keeps the whole model's
  hidden state, material and initial condition: each shell gets them, as a STEP model's
  bodies do.
