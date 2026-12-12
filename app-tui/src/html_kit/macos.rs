//! The AppKit calls the window needs on macOS.

use objc2::rc::Retained;
use objc2_app_kit::NSView;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;
use wry::{WebView, WebViewBuilder};

/// `builder.build(window)`, leaving winit's view as the window's content view.
///
/// wry makes a view of its own the content view. winit 0.30 takes the content view to be its own class whenever the window
/// gains or loses key focus, so switching to another program then crashed the window (abort or segmentation fault). Put
/// winit's view back and keep wry's view inside it, where it still resizes with the window. (`build_as_child` avoids the
/// swap too, but a child web view gets no Command-key shortcuts, so no paste.)
pub fn build(builder: WebViewBuilder, window: &Window) -> wry::Result<WebView> {
    let content = view_of(window).and_then(|view| Some((view.window()?, view)));
    let webview = builder.build(window)?;
    if let Some((ns_window, view)) = content {
        if let Some(wrapper) = ns_window.contentView().filter(|current| *current != view) {
            ns_window.setContentView(Some(&view));
            wrapper.setFrame(view.bounds());
            view.addSubview(&wrapper);
            // Taking the view out of the window dropped the keyboard focus.
            webview.focus()?;
        }
    }
    Ok(webview)
}

/// The view winit created for the window.
fn view_of(window: &Window) -> Option<Retained<NSView>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    // SAFETY: winit hands out a pointer to its own live `NSView`; retaining it keeps it alive for as long as we hold it.
    unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<NSView>()) }
}

/// Give up key focus, which runs the same delegate call as switching to another program. A self test ends with it, so a
/// window that would crash on losing focus writes no report and fails.
pub fn resign_key(window: &Window) {
    if let Some(ns_window) = view_of(window).and_then(|v| v.window()) {
        ns_window.resignKeyWindow();
    }
}
