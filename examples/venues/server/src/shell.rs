//! The HTML page the server renders into: Vite's `index.html`.

use std::io;

use rust_rsc::HtmlShell;

/// The built web app (`npm run build` in `examples/venues/web`).
pub const WEB_DIST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/dist");
/// The web app's source, used by debug builds together with Vite's dev server.
const WEB_SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../web");
const VITE_DEV_SERVER: &str = "http://localhost:5173";
const ENTRY_SCRIPT: &str = r#"<script type="module" src="/src/main.tsx"></script>"#;

/// Release builds use the built `index.html`. Debug builds use the source
/// `index.html` and load the scripts from Vite's dev server, with hot reload.
pub fn load() -> io::Result<HtmlShell> {
    let template = if cfg!(debug_assertions) {
        let source = std::fs::read_to_string(format!("{WEB_SRC}/index.html"))?;
        source.replace(ENTRY_SCRIPT, &vite_dev_scripts())
    } else {
        std::fs::read_to_string(format!("{WEB_DIST}/index.html"))?
    };
    HtmlShell::new(&template).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// What Vite's backend integration guide asks a server to put in the page.
fn vite_dev_scripts() -> String {
    format!(
        r#"<script type="module">
import RefreshRuntime from "{VITE_DEV_SERVER}/@react-refresh";
RefreshRuntime.injectIntoGlobalHook(window);
window.$RefreshReg$ = () => {{}};
window.$RefreshSig$ = () => (type) => type;
window.__vite_plugin_react_preamble_installed__ = true;
</script>
<script type="module" src="{VITE_DEV_SERVER}/@vite/client"></script>
<script type="module" src="{VITE_DEV_SERVER}/src/main.tsx"></script>"#
    )
}
