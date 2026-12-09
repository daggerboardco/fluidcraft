### Added

- The 3D view can roll: tilt a 3D mouse's cap to a side and the model rolls with
  it, in the setup and Results views. Home, Fit and the axis views are level
  again, dragging and the arrow keys follow the rolled view, and a study keeps
  its setup view's roll (#258).

### Fixed

- A 3D mouse moves the model the way its cap goes, calibrated or not: pushing
  moves the model away and pulling brings it closer, lifting and pressing move it
  up and down, and a twist turns it. A calibrated one zoomed when lifted, turned
  when tilted to a side and ignored a twist. Saved calibrations keep working
  (#258).
- A study opens with the view it was saved with: reading its model again no
  longer fits the view a moment later (#258).
