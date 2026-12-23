//! A web page in a window of its own, shown by the WebView2 of Windows. Only for services that let
//! nobody in without their own page: nothing of it stays in memory once the window is closed.
use std::path::Path;
use std::time::{Duration, Instant};
#[cfg(windows)]
use {
    std::{cell::RefCell, rc::Rc, sync::mpsc},
    webview2_com::{take_pwstr, AddScriptToExecuteOnDocumentCreatedCompletedHandler, CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler, GetCookiesCompletedHandler, Microsoft::Web::WebView2::Win32::*, WebMessageReceivedEventHandler},
    windows::{
        core::{w, Interface, HSTRING, PCWSTR, PWSTR},
        Win32::{
            Foundation::{E_POINTER, HWND, LPARAM, LRESULT, RECT, WPARAM},
            System::{Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED}, LibraryLoader::GetModuleHandleW},
            UI::WindowsAndMessaging::*,
        },
    },
};

pub struct Visit<'a> {
    /// Where its cookies are kept.
    pub folder: &'a Path,
    pub url: &'a str,
    /// Without a title nobody sees the window.
    pub title: Option<&'a str>,
    /// Runs in each page before its own scripts.
    pub script: Option<String>,
    /// Pages from here may post messages.
    pub from: &'a str,
    pub patience: Duration,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gone {
    /// The listener closed it.
    Closed,
    Late,
    /// There is no WebView2 on this computer.
    Missing,
}

#[cfg(windows)]
pub struct View {
    web: ICoreWebView2,
    said: Rc<RefCell<Vec<String>>>,
}
#[cfg(windows)]
impl View {
    pub fn url(&self) -> String {
        let mut url = PWSTR::null();
        // SAFETY: fills in a string that `take_pwstr` frees.
        unsafe { self.web.Source(&mut url).map(|_| take_pwstr(url)).unwrap_or_default() }
    }
    /// The cookies a request to `url` would carry.
    pub fn cookies(&self, url: &str) -> String {
        let (tx, rx) = mpsc::channel();
        let (web, url) = (self.web.clone(), HSTRING::from(url));
        // SAFETY: plain calls on objects of this thread.
        let asked = GetCookiesCompletedHandler::wait_for_async_operation(
            Box::new(move |done| unsafe { web.cast::<ICoreWebView2_2>()?.CookieManager()?.GetCookies(&url, &done).map_err(Into::into) }),
            Box::new(move |code, list| unsafe {
                code?;
                let (mut out, mut count) = (Vec::new(), 0);
                let Some(list) = list else { return Ok(()) };
                list.Count(&mut count)?;
                for n in 0..count {
                    let (cookie, mut name, mut value) = (list.GetValueAtIndex(n)?, PWSTR::null(), PWSTR::null());
                    cookie.Name(&mut name)?;
                    cookie.Value(&mut value)?;
                    out.push(format!("{}={}", take_pwstr(name), take_pwstr(value)))
                }
                let _ = tx.send(out.join("; "));
                Ok(())
            }),
        );
        asked.ok().and_then(|_| rx.try_recv().ok()).unwrap_or_default()
    }
    /// What the script posted since the last time.
    pub fn said(&self) -> Vec<String> {
        std::mem::take(&mut self.said.borrow_mut())
    }
}

/// Shows the page and `look`s at it a few times a second, until that has what it needs. Blocks.
#[cfg(windows)]
pub fn visit<T: Send>(v: &Visit, look: impl FnMut(&View) -> Option<T> + Send) -> Result<T, Gone> {
    // The window lives on a thread of its own, with a message loop.
    std::thread::scope(|s| {
        let run = s.spawn(move || unsafe {
            let apartment = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let out = show(v, look);
            if apartment { CoUninitialize() }
            out
        });
        run.join().unwrap_or(Err(Gone::Missing))
    })
}

#[cfg(windows)]
unsafe extern "system" fn window(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_SIZE {
        let controller = GetWindowLongPtrW(h, GWLP_USERDATA) as *const ICoreWebView2Controller;
        if let Some(c) = controller.as_ref() {
            let mut area = RECT::default();
            if GetClientRect(h, &mut area).is_ok() { let _ = c.SetBounds(area); }
        }
    }
    DefWindowProcW(h, m, w, l)
}

#[cfg(windows)]
unsafe fn show<T>(v: &Visit, mut look: impl FnMut(&View) -> Option<T>) -> Result<T, Gone> {
    let missing = |_| Gone::Missing;
    let module = GetModuleHandleW(None).map_err(missing)?;
    let class = w!("WavlySignIn");
    // It is there already the second time.
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window), hInstance: module.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
    let (w, h) = if v.title.is_some() { (540, 740) } else { (1280, 820) };
    let at = |screen: i32, size: i32| ((GetSystemMetrics(if screen == 0 { SM_CXSCREEN } else { SM_CYSCREEN }) - size) / 2).max(0);
    let hwnd = CreateWindowExW(Default::default(), class, &HSTRING::from(v.title.unwrap_or_default()), WS_OVERLAPPEDWINDOW, at(0, w), at(1, h), w, h, None, None, Some(module.into()), None).map_err(missing)?;
    struct Window(HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: a window of this thread, or none any more.
            unsafe { SetWindowLongPtrW(self.0, GWLP_USERDATA, 0); let _ = DestroyWindow(self.0); }
        }
    }
    let _window = Window(hwnd);

    let (tx, rx) = mpsc::channel();
    let folder = HSTRING::from(v.folder);
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |done| CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &done).map_err(Into::into)),
        Box::new(move |code, env| {
            code?;
            let _ = tx.send(env.ok_or_else(|| windows::core::Error::from(E_POINTER))?);
            Ok(())
        }),
    ).map_err(|_| Gone::Missing)?;
    let env = rx.try_recv().map_err(|_| Gone::Missing)?;
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |done| env.CreateCoreWebView2Controller(hwnd, &done).map_err(Into::into)),
        Box::new(move |code, c| {
            code?;
            let _ = tx.send(c.ok_or_else(|| windows::core::Error::from(E_POINTER))?);
            Ok(())
        }),
    ).map_err(|_| Gone::Missing)?;
    // On the heap, so the address the window keeps stays good. It goes after the window does.
    let controller = Box::new(rx.try_recv().map_err(|_| Gone::Missing)?);
    let web = controller.CoreWebView2().map_err(missing)?;
    if let Some(script) = &v.script {
        let (web, script) = (web.clone(), CoTaskMemPWSTR::from(script.as_str()));
        AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
            Box::new(move |done| web.AddScriptToExecuteOnDocumentCreated(*script.as_ref().as_pcwstr(), &done).map_err(Into::into)),
            Box::new(|code, _| code),
        ).map_err(|_| Gone::Missing)?;
    }
    let said = Rc::new(RefCell::new(Vec::new()));
    let (heard, from, mut token) = (said.clone(), v.from.to_owned(), 0);
    web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut source, mut text) = (PWSTR::null(), PWSTR::null());
        args.Source(&mut source)?;
        if take_pwstr(source).starts_with(&from) && args.TryGetWebMessageAsString(&mut text).is_ok() {
            heard.borrow_mut().push(take_pwstr(text))
        }
        Ok(())
    })), &mut token).map_err(missing)?;
    let mut area = RECT::default();
    let _ = GetClientRect(hwnd, &mut area);
    controller.SetBounds(area).map_err(missing)?;
    controller.SetIsVisible(true).map_err(missing)?;
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, &*controller as *const _ as isize);
    web.Navigate(&HSTRING::from(v.url)).map_err(missing)?;
    if v.title.is_some() {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }

    let view = View { web, said };
    let (start, mut looked) = (Instant::now(), Instant::now());
    SetTimer(Some(hwnd), 1, 250, None);
    let mut msg = MSG::default();
    let out = loop {
        if GetMessageW(&mut msg, None, 0, 0).0 <= 0 { break Err(Gone::Closed) }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
        if !IsWindow(Some(hwnd)).as_bool() { break Err(Gone::Closed) }
        if looked.elapsed() < Duration::from_millis(240) { continue }
        looked = Instant::now();
        if let Some(found) = look(&view) { break Ok(found) }
        if start.elapsed() > v.patience { break Err(Gone::Late) }
    };
    let _ = controller.Close();
    out
}

// shortcut: signing in to YouTube Music and Spotify needs Windows, use WebKit for a release elsewhere
#[cfg(not(windows))]
pub struct View;
#[cfg(not(windows))]
impl View {
    pub fn url(&self) -> String { String::new() }
    pub fn cookies(&self, _: &str) -> String { String::new() }
    pub fn said(&self) -> Vec<String> { Vec::new() }
}
#[cfg(not(windows))]
pub fn visit<T: Send>(_: &Visit, _: impl FnMut(&View) -> Option<T> + Send) -> Result<T, Gone> {
    let _ = (Instant::now(), Duration::ZERO);
    Err(Gone::Missing)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// `cargo test -p wavly -- --ignored a_page_opens`.
    #[test]
    #[ignore = "needs the network and WebView2"]
    fn a_page_opens_runs_its_script_and_talks_back() {
        let dir = tempfile::tempdir().unwrap();
        let script = "document.cookie='a=b;path=/'; window.chrome.webview.postMessage('hello ' + location.hostname)".to_owned();
        let mut heard = Vec::new();
        let v = Visit { folder: dir.path(), url: "https://example.com/", title: None, script: Some(script), from: "https://example.com", patience: Duration::from_secs(20) };
        let out = visit(&v, |v| {
            heard.extend(v.said());
            (!heard.is_empty()).then(|| (v.url(), v.cookies("https://example.com/"), heard.join(",")))
        });
        assert_eq!(out.unwrap(), ("https://example.com/".into(), "a=b".into(), "hello example.com".into()));
        let v = Visit { patience: Duration::from_millis(600), ..v };
        assert_eq!(visit(&v, |_| None::<()>), Err(Gone::Late))
    }
}
