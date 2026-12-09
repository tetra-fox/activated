//! The macOS backend: a click-through borderless window on one screen.

mod geometry;
mod overlay;

use std::cell::RefCell;

use anyhow::{Context, Result};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
  NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSEvent,
  NSEventModifierFlags, NSEventType, NSScreen, NSWorkspace,
  NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol, NSPoint};

use crate::output::{self, Wanted};
use crate::render::{Renderer, Slot, Spec};
use geometry::Screen;
use overlay::Overlay;

/// A window and the bitmap last rendered for it.
struct Shown {
  overlay: Overlay,
  slot: Slot,
}

struct App {
  renderer: Renderer,
  wanted: Wanted,
  /// One window for each screen the watermark shows on.
  shown: Vec<Shown>,
  /// The error that stopped the application.
  failure: Option<anyhow::Error>,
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
  fn redraw(&mut self, mtm: MainThreadMarker) -> Result<()> {
    let targets = self.targets(mtm);
    for shown in self.shown.iter().skip(targets.len()) {
      shown.overlay.hide();
    }
    self.shown.truncate(targets.len());
    while self.shown.len() < targets.len() {
      self.shown.push(Shown {
        overlay: Overlay::new(mtm)?,
        slot: Slot::default(),
      });
    }

    for (screen, Shown { overlay, slot }) in targets.iter().zip(&mut self.shown) {
      let geometry = Screen {
        frame: screen.frame(),
        visible: screen.visibleFrame(),
        factor: screen.backingScaleFactor(),
      };
      let frame = self.renderer.frame(slot, &geometry.target()?)?;
      if frame.is_empty() {
        overlay.hide();
        continue;
      }
      // Windows blends without color management, so the pixels are passed on as
      // values of the screen's own color space
      let space = screen
        .colorSpace()
        .and_then(|space| space.CGColorSpace())
        .context("screen has no color space")?;
      let placement = geometry.place(frame.origin, frame.size);
      overlay.show(frame.bitmap, &placement, geometry.factor, &space)?;
    }
    Ok(())
  }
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
      let mut app = self.ivars().borrow_mut();
      if let Err(error) = app.redraw(mtm) {
        app.failure = Some(error);
        stop(mtm);
      }
    }
  }

  impl Delegate {
    // sent when one of the display options in the Accessibility settings
    // changes, of which the contrast is one
    #[unsafe(method(displayOptionsChanged:))]
    fn display_options_changed(&self, _: &NSNotification) {
      let mtm = self.mtm();
      let mut app = self.ivars().borrow_mut();
      if app.renderer.set_high_contrast(system_contrast())
        && let Err(error) = app.redraw(mtm)
      {
        app.failure = Some(error);
        stop(mtm);
      }
    }
  }
);

impl Delegate {
  fn new(mtm: MainThreadMarker, app: App) -> Retained<Delegate> {
    let this = Delegate::alloc(mtm).set_ivars(RefCell::new(app));
    // SAFETY: NSObject's init takes no arguments and returns the receiver
    unsafe { msg_send![super(this), init] }
  }
}

/// Makes the running application return from `run`.
fn stop(mtm: MainThreadMarker) {
  let application = NSApplication::sharedApplication(mtm);
  application.stop(None);
  // the loop looks at the stop request after an event, and none may come
  let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
    NSEventType::ApplicationDefined,
    NSPoint::ZERO,
    NSEventModifierFlags::empty(),
    0.0,
    0,
    None,
    0,
    0,
    0,
  )
  .expect("an application-defined event has no invalid arguments");
  application.postEvent_atStart(&event, true);
}

/// Shows `spec` as an overlay until the session ends.
///
/// Screens go by the names System Settings lists them under. The primary
/// screen is the one with the menu bar. `high_contrast` is `None` to follow
/// "Increase contrast" in the Accessibility settings.
///
/// # Errors
///
/// Fails when not called on the main thread, or when the watermark cannot be
/// rendered or shown.
pub fn run(spec: Spec, wanted: Wanted, high_contrast: Option<bool>) -> Result<()> {
  let mtm = MainThreadMarker::new().context("not started on the main thread")?;
  let application = NSApplication::sharedApplication(mtm);
  // no Dock icon and no menu bar
  application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

  let mut app = App {
    renderer: Renderer::new(spec, high_contrast.unwrap_or_else(system_contrast))?,
    wanted,
    shown: Vec::new(),
    failure: None,
  };
  let names = names(&screens(mtm));
  let names: Vec<Option<&str>> = names.iter().map(|name| Some(name.as_str())).collect();
  output::warn_missing(&names, &app.wanted);
  app.redraw(mtm)?;

  let delegate = Delegate::new(mtm, app);
  application.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
  if high_contrast.is_none() {
    // SAFETY: the delegate has a method of that name that takes the
    // notification, and the notification's object is not looked at
    unsafe {
      NSWorkspace::sharedWorkspace()
        .notificationCenter()
        .addObserver_selector_name_object(
          &delegate,
          sel!(displayOptionsChanged:),
          Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
          None,
        );
    }
  }
  application.run();
  let failure = delegate.ivars().borrow_mut().failure.take();
  Err(failure.expect("only a failure stops the application"))
}
