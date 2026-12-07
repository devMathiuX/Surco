//! Ventana para entrar con Google, dentro de Surco (Windows y macOS).
//!
//! Corre en un proceso aparte (`surco --entrar-con-google`): abre la página
//! real de Google en la vista web del sistema (WebView2 en Windows,
//! WKWebView en macOS) y, cuando vuelve a youtube.com con la sesión
//! abierta, escribe las cookies de youtube.com (formato `cookies.txt`) en
//! la salida estándar y se cierra. Así no depende de qué navegador use la
//! persona (Chrome, Edge y Brave no dejan leer su sesión en Windows).
//!
//! Va en otro proceso porque la ventana y la vista web necesitan su propio
//! bucle de eventos en el hilo principal, que en Surco ya usa iced.

use std::io::Write;

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};
use wry::{PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

use crate::youtube::is_youtube;

/// Argumento con el que Surco abre esta ventana.
pub const ARG: &str = "--entrar-con-google";

/// Página de Google para entrar a YouTube (vuelve a youtube.com).
const SIGN_IN_URL: &str = surco_provider::login::SIGN_IN_URL;

/// WKWebView no se presenta como Safari y Google podría no dejar entrar.
#[cfg(target_os = "macos")]
const MAC_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";

/// Veces que se vuelven a mirar las cookies después de llegar a YouTube
/// (pueden tardar en aparecer), una por segundo.
const RETRIES: u32 = 15;

enum Event {
    /// Terminó de cargar una página.
    Loaded(String),
    /// Volver a mirar las cookies.
    Retry(u32),
}

struct App {
    proxy: EventLoopProxy<Event>,
    window: Option<Window>,
    webview: Option<WebView>,
    /// Carpeta de datos de la vista web (WebView2 no puede escribir al
    /// lado del programa). Se borra al terminar.
    context: WebContext,
    checking: bool,
}

/// Abre la ventana y termina cuando la persona entra o la cierra.
pub fn run() -> anyhow::Result<()> {
    let data = crate::youtube::temp_dir().map(|d| d.join("vista-web"));
    // Lo que haya quedado de una vez anterior.
    if let Some(d) = &data {
        let _ = std::fs::remove_dir_all(d);
    }
    let event_loop = EventLoop::<Event>::with_user_event().build()?;
    let mut app = App {
        proxy: event_loop.create_proxy(),
        window: None,
        webview: None,
        context: WebContext::new(data.clone()),
        checking: false,
    };
    let result = event_loop.run_app(&mut app);
    // Cerrar la vista web antes de borrar sus datos.
    drop(app);
    if let Some(d) = &data {
        let _ = std::fs::remove_dir_all(d);
    }
    result?;
    Ok(())
}

impl App {
    /// Si ya hay sesión, la escribe y cierra. Si no, vuelve a mirar en un
    /// segundo (hasta [`RETRIES`] veces).
    fn check(&mut self, event_loop: &ActiveEventLoop, attempt: u32) {
        let Some(webview) = &self.webview else { return };
        // `cookies_for_url` en macOS deja afuera las de `.youtube.com`:
        // se piden todas y se filtran acá.
        let jar = match webview.cookies() {
            Ok(cookies) => netscape(&cookies),
            Err(e) => {
                eprintln!("surco: no se pudieron leer las cookies: {e}");
                String::new()
            }
        };
        if surco_provider::login::is_logged_in(&jar) {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(jar.as_bytes());
            let _ = out.flush();
            event_loop.exit();
            return;
        }
        if attempt < RETRIES {
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let _ = proxy.send_event(Event::Retry(attempt + 1));
            });
        } else {
            self.checking = false;
            // Para el mensaje de error si cierra la ventana: qué cookies hay
            // (solo los nombres).
            let names: Vec<&str> = jar
                .lines()
                .filter(|l| !l.starts_with("# "))
                .filter_map(|l| l.split('\t').nth(5))
                .collect();
            eprintln!(
                "surco: llegó a YouTube pero sin la sesión (cookies: {})",
                names.join(", ")
            );
        }
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Surco: entrar con Google")
            .with_inner_size(LogicalSize::new(480.0, 720.0));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("surco: no se pudo abrir la ventana: {e}");
                event_loop.exit();
                return;
            }
        };
        let proxy = self.proxy.clone();
        // Ventana privada: lo de Google no queda guardado en la vista web,
        // solo las cookies de YouTube que se le pasan a Surco.
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_incognito(true)
            .with_url(SIGN_IN_URL)
            .with_on_page_load_handler(move |event, url| {
                if matches!(event, PageLoadEvent::Finished) {
                    let _ = proxy.send_event(Event::Loaded(url));
                }
            });
        #[cfg(target_os = "macos")]
        let builder = builder.with_user_agent(MAC_USER_AGENT);
        match builder.build(&window) {
            Ok(webview) => self.webview = Some(webview),
            Err(e) => {
                eprintln!("surco: no se pudo abrir la vista web: {e}");
                event_loop.exit();
                return;
            }
        }
        self.window = Some(window);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        match event {
            Event::Loaded(url) if is_youtube(&url) && !self.checking => {
                self.checking = true;
                self.check(event_loop, 0);
            }
            Event::Loaded(_) => {}
            Event::Retry(n) => self.check(event_loop, n),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let (Some(webview), Some(window)) = (&self.webview, &self.window) {
                    let size = size.to_logical::<f64>(window.scale_factor());
                    let _ = webview.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, 0.0).into(),
                        size: LogicalSize::new(size.width, size.height).into(),
                    });
                }
            }
            _ => {}
        }
    }
}

/// Las cookies en formato `cookies.txt` (Netscape), el que lee yt-dlp.
fn netscape(cookies: &[wry::cookie::Cookie<'static>]) -> String {
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    let youtube = |d: &str| {
        let d = d.trim_start_matches('.');
        d == "youtube.com" || d.ends_with(".youtube.com")
    };
    for c in cookies.iter().filter(|c| c.domain().is_some_and(youtube)) {
        out.push_str(&crate::youtube::netscape_line(&crate::youtube::JarCookie {
            name: c.name(),
            value: c.value(),
            domain: c.domain(),
            path: c.path(),
            secure: c.secure().unwrap_or(false),
            http_only: c.http_only().unwrap_or(false),
            expires: c.expires_datetime().map(|t| t.unix_timestamp()),
        }));
    }
    out
}
