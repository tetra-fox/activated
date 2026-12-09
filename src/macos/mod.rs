//! The macOS backend: a click-through borderless window on each chosen screen.

mod geometry;
mod overlay;

use std::cell::RefCell;
use std::ptr::NonNull;

use anyhow::{Context, Result, anyhow};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
  NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSScreen, NSWorkspace,
  NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol, NSOperationQueue};

use crate::output::{self, Problem, Wanted};
use crate::render::{Renderer, Slot, Spec};
use geometry::Screen;
use overlay::Overlay;

/// A window and the bitmap last rendered for it.
struct Shown {
  overlay: Overlay,
  slot: Slot,
  problem: Problem,
}

struct App {
  renderer: Renderer,
  wanted: Wanted,
  /// One window for each screen the watermark shows on.
  shown: Vec<Shown>,
  /// The problem last met while making a window.
  creation: Problem,
}

/// Whether "Increase contrast" is on in the Accessibility settings.
fn system_contrast() -> bool {
  NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast()
}

/// Returns the connected screens, the primary one first.
fn screens(mtm: MainThreadMarker) -> Vec<Retained<NSScreen>> {
  NSScreen::screens(mtm).into_iter().collect()
}

/// Returns the name of each of `screens`, as System Settings lists them.
fn names(screens: &[Retained<NSScreen>]) -> Vec<String> {
  screens
    .iter()
    .map(|screen| screen.localizedName().to_string())
    .collect()
}

impl App {
  /// Returns the screens to show on.
  fn targets(&self, mtm: MainThreadMarker) -> Vec<Retained<NSScreen>> {
    let screens = screens(mtm);
    let names = names(&screens);
    let names: Vec<Option<&str>> = names.iter().map(|name| Some(name.as_str())).collect();
    // no ranking: the first screen listed is the primary one
    let picked = output::pick(&names, &[], &self.wanted);
    screens
      .into_iter()
      .enumerate()
      .filter(|(index, _)| picked.contains(index))
      .map(|(_, screen)| screen)
      .collect()
  }

  /// Renders for the screens as they are now and shows the results there, one
  /// window to a screen.
  ///
  /// A screen that cannot be drawn on loses its watermark until a later
  /// change draws it, and the others stay as they are.
  fn redraw(&mut self, mtm: MainThreadMarker) {
    let targets = self.targets(mtm);
    for shown in self.shown.iter().skip(targets.len()) {
      shown.overlay.hide();
    }
    self.shown.truncate(targets.len());
    while self.shown.len() < targets.len() {
      let overlay = Overlay::new(mtm);
      self.creation.report("a screen", &overlay);
      let Ok(overlay) = overlay else {
        break;
      };
      self.shown.push(Shown {
        overlay,
        slot: Slot::default(),
        problem: Problem::default(),
      });
    }

    for (screen, shown) in targets.iter().zip(&mut self.shown) {
      let result = draw(&self.renderer, screen, &shown.overlay, &mut shown.slot);
      if result.is_err() {
        shown.overlay.hide();
      }
      shown
        .problem
        .report(&screen.localizedName().to_string(), &result);
    }
  }
}

/// Renders for `screen` as it is now and shows the result in `overlay`.
fn draw(renderer: &Renderer, screen: &NSScreen, overlay: &Overlay, slot: &mut Slot) -> Result<()> {
  let geometry = Screen {
    frame: screen.frame(),
    visible: screen.visibleFrame(),
    factor: screen.backingScaleFactor(),
  };
  let frame = renderer.frame(slot, &geometry.target()?)?;
  if frame.is_empty() {
    overlay.hide();
    return Ok(());
  }
  // Windows blends without color management, so the pixels are passed on as
  // values of the screen's own color space
  let space = screen
    .colorSpace()
    .and_then(|space| space.CGColorSpace())
    .context("screen has no color space")?;
  let placement = geometry.place(frame.origin, frame.size);
  overlay.show(frame.bitmap, &placement, geometry.factor, &space)
}

define_class!(
  // SAFETY: NSObject has no requirements for subclasses, and Delegate has no Drop
  #[unsafe(super(NSObject))]
  #[thread_kind = MainThreadOnly]
  #[ivars = RefCell<App>]
  struct Delegate;

  unsafe impl NSObjectProtocol for Delegate {}

  unsafe impl NSApplicationDelegate for Delegate {
    // sent when a screen is added, removed, moved or resized, and when the
    // Dock or the menu bar changes the work area
    #[unsafe(method(applicationDidChangeScreenParameters:))]
    fn screen_parameters_changed(&self, _: &NSNotification) {
      let mtm = self.mtm();
      self.ivars().borrow_mut().redraw(mtm);
    }
  }
);

impl Delegate {
  fn new(mtm: MainThreadMarker, app: App) -> Retained<Delegate> {
    let this = Delegate::alloc(mtm).set_ivars(RefCell::new(app));
    // SAFETY: NSObject's init takes no arguments and returns the receiver
    unsafe { msg_send![super(this), init] }
  }

  /// Draws every window again when the contrast setting is a change.
  fn display_options_changed(&self) {
    let mtm = self.mtm();
    let mut app = self.ivars().borrow_mut();
    if app.renderer.set_high_contrast(system_contrast()) {
      app.redraw(mtm);
    }
  }
}

/// Hands a change of the display options in the Accessibility settings, of
/// which the contrast is one, to the application's delegate.
fn display_options_changed(_: NonNull<NSNotification>) {
  let mtm = MainThreadMarker::new().expect("the main queue runs on the main thread");
  let delegate = NSApplication::sharedApplication(mtm)
    .delegate()
    .expect("the delegate is set before the application runs");
  AsRef::<AnyObject>::as_ref(&*delegate)
    .downcast_ref::<Delegate>()
    .expect("the application's delegate is a Delegate")
    .display_options_changed();
}

/// Shows `spec` as an overlay until the session ends.
///
/// Screens go by the names System Settings lists them under. The primary
/// screen is the one with the menu bar. `high_contrast` is `None` to follow
/// "Increase contrast" in the Accessibility settings.
///
/// # Errors
///
/// Fails when not called on the main thread, when the font cannot be read,
/// or when the application stops.
pub fn run(spec: Spec, wanted: Wanted, high_contrast: Option<bool>) -> Result<()> {
  let mtm = MainThreadMarker::new().context("not started on the main thread")?;
  let application = NSApplication::sharedApplication(mtm);
  // no Dock icon and no menu bar
  application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

  let mut app = App {
    renderer: Renderer::new(spec, high_contrast.unwrap_or_else(system_contrast))?,
    wanted,
    shown: Vec::new(),
    creation: Problem::default(),
  };
  let names = names(&screens(mtm));
  let names: Vec<Option<&str>> = names.iter().map(|name| Some(name.as_str())).collect();
  output::warn_missing(&names, &app.wanted);
  app.redraw(mtm);

  let delegate = Delegate::new(mtm, app);
  application.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
  // the token is held for as long as the application runs
  let _observer = high_contrast.is_none().then(|| {
    let block = RcBlock::new(display_options_changed);
    // SAFETY: no object is given to match, the main queue runs the block on
    // the main thread, and the block captures nothing, so it may be sent to
    // any thread
    unsafe {
      NSWorkspace::sharedWorkspace()
        .notificationCenter()
        .addObserverForName_object_queue_usingBlock(
          Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
          None,
          Some(&NSOperationQueue::mainQueue()),
          &block,
        )
    }
  });
  // nothing here stops the application, so this returns when the system does
  application.run();
  Err(anyhow!("application stopped"))
}
