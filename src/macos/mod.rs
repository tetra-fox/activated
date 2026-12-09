//! The macOS backend: a click-through borderless window on one screen.

mod geometry;
mod overlay;

use std::cell::RefCell;

use anyhow::{Context, Result};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
  NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSEvent,
  NSEventModifierFlags, NSEventType, NSScreen,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol, NSPoint};

use crate::render::{Cache, Spec};
use crate::watermark::{position, units};
use geometry::Screen;
use overlay::Overlay;

struct App {
  cache: Cache,
  wanted: Option<String>,
  overlay: Overlay,
  /// The error that stopped the application.
  failure: Option<anyhow::Error>,
}

impl App {
  /// Returns the screen to show on: the one named `wanted`, else the primary
  /// one, which AppKit lists first.
  fn screen(&self, mtm: MainThreadMarker) -> Option<Retained<NSScreen>> {
    let mut screens = NSScreen::screens(mtm).into_iter();
    match &self.wanted {
      Some(wanted) => screens.find(|screen| screen.localizedName().to_string() == *wanted),
      None => screens.next(),
    }
  }

  /// Renders for the screen as it is now and shows the result there. Without
  /// a screen to show on, nothing is shown.
  fn redraw(&mut self, mtm: MainThreadMarker) -> Result<()> {
    let Some(screen) = self.screen(mtm) else {
      self.overlay.hide();
      return Ok(());
    };
    let geometry = Screen {
      frame: screen.frame(),
      visible: screen.visibleFrame(),
      factor: screen.backingScaleFactor(),
    };
    let dpi = units::dpi(geometry.scale_120()?);
    let bitmap = self.cache.get(dpi, geometry.width()?)?;
    let size = (
      i32::try_from(bitmap.width())?,
      i32::try_from(bitmap.height())?,
    );
    if size.0 == 0 || size.1 == 0 {
      self.overlay.hide();
      return Ok(());
    }
    let origin = position::origin(geometry.work_edges()?, size);
    // Windows blends without color management, so the pixels are passed on as
    // values of the screen's own color space
    let space = screen
      .colorSpace()
      .and_then(|space| space.CGColorSpace())
      .context("screen has no color space")?;
    let placement = geometry.place(origin, size);
    self
      .overlay
      .show(bitmap, &placement, geometry.factor, &space)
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
/// `output` is the name of the screen to show on, as System Settings lists
/// it. Without it the primary screen is used, the one with the menu bar.
///
/// # Errors
///
/// Fails when not called on the main thread, or when the watermark cannot be
/// rendered or shown.
pub fn run(spec: Spec, output: Option<String>) -> Result<()> {
  let mtm = MainThreadMarker::new().context("not started on the main thread")?;
  let application = NSApplication::sharedApplication(mtm);
  // no Dock icon and no menu bar
  application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

  let mut app = App {
    cache: Cache::new(spec),
    wanted: output,
    overlay: Overlay::new(mtm)?,
    failure: None,
  };
  if let Some(wanted) = &app.wanted
    && app.screen(mtm).is_none()
  {
    eprintln!("activated: output {wanted} is not connected, waiting for it");
  }
  app.redraw(mtm)?;

  let delegate = Delegate::new(mtm, app);
  application.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
  application.run();
  let failure = delegate.ivars().borrow_mut().failure.take();
  Err(failure.expect("only a failure stops the application"))
}
