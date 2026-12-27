use anyhow::Error;
use dirs::config_dir;
use ini::Ini;
#[cfg(feature = "term")]
use rat_salsa::{
    SalsaAppContext, SalsaContext, TryAsRef,
    event::{QuitEvent, RenderedEvent},
};
#[cfg(feature = "wgpu")]
use rat_salsa_wgpu::{
    SalsaAppContext, SalsaContext, TryAsRef,
    event::{QuitEvent, RenderedEvent, WindowEventState, winit_to_crossterm_event},
};
use rat_theme4::palette::Palette;
use rat_theme4::theme::SalsaTheme;
use rat_widget::text::Locale;
use rat_widget::textarea::TextWrap;
use ratatui::crossterm::event::Event;
use std::path::PathBuf;
use std::str::FromStr;
use sys_locale::get_locale;
#[cfg(feature = "wgpu")]
use winit::event::WindowEvent;

#[derive(Debug)]
pub struct GlobalState {
    ctx: SalsaAppContext<VIEvent, Error>,
    pub cfg: RVimConfig,
    pub theme: SalsaTheme,
}

impl SalsaContext<VIEvent, Error> for GlobalState {
    fn set_salsa_ctx(&mut self, app_ctx: SalsaAppContext<VIEvent, Error>) {
        self.ctx = app_ctx;
    }

    fn salsa_ctx(&self) -> &SalsaAppContext<VIEvent, Error> {
        &self.ctx
    }
}

impl GlobalState {
    pub fn new(cfg: RVimConfig, theme: SalsaTheme) -> Self {
        Self {
            ctx: Default::default(),
            cfg,
            theme,
        }
    }

    pub fn palette(&self) -> &Palette {
        &self.theme.p
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum VIEvent {
    NoOp,
    Event(Event),
    Rendered,
    Quit,
    StoreConfig,
}

impl From<RenderedEvent> for VIEvent {
    fn from(_: RenderedEvent) -> Self {
        Self::Rendered
    }
}

impl From<QuitEvent> for VIEvent {
    fn from(_: QuitEvent) -> Self {
        Self::Quit
    }
}

#[cfg(feature = "wgpu")]
impl TryFrom<(&WindowEvent, &WindowEventState)> for VIEvent {
    type Error = ();

    fn try_from(value: (&WindowEvent, &WindowEventState)) -> Result<Self, Self::Error> {
        winit_to_crossterm_event(value).map(|v| Self::Event(v))
    }
}

impl TryAsRef<Event> for VIEvent {
    fn try_as_ref(&self) -> Option<&Event> {
        match self {
            VIEvent::Event(e) => Some(e),
            _ => None,
        }
    }
}

impl From<Event> for VIEvent {
    fn from(value: Event) -> Self {
        Self::Event(value)
    }
}

#[derive(Debug)]
pub struct RVimConfig {
    pub loc: Locale,

    pub theme: String,

    pub font: String,
    pub font_size: u32,
    pub window: String,

    pub load_file: Option<PathBuf>,

    pub wrap: TextWrap,
    pub linenr: bool,
}

impl Default for RVimConfig {
    fn default() -> Self {
        let loc = get_locale().unwrap_or("en-US".into()).replace('-', "_");
        let locale = Locale::from_str(&loc).unwrap_or(Locale::POSIX);

        Self {
            loc: locale,
            theme: "Imperial".to_string(),
            font: Default::default(),
            font_size: 20,
            window: Default::default(),
            load_file: None,
            wrap: TextWrap::Shift,
            linenr: false,
        }
    }
}

impl RVimConfig {
    pub fn load() -> Result<RVimConfig, Error> {
        if let Some(config) = config_dir() {
            let config = config.join("rvim").join("rvim.ini");
            if config.exists() {
                let ini = Ini::load_from_file(config)?;
                let sec = ini.general_section();

                let theme = sec.get("theme").unwrap_or("Imperial").to_string();

                let font = sec.get("font").unwrap_or("").trim().to_string();
                let font_size = sec
                    .get("font-size")
                    .unwrap_or("20")
                    .parse()
                    .unwrap_or(20u32);
                let window = sec.get("window").unwrap_or("").to_string();

                let wrap = parse_wrap(sec.get("wrap_text").unwrap_or_default());
                let linenr = sec
                    .get("show_linenr")
                    .unwrap_or("true")
                    .parse()
                    .unwrap_or(true);

                Ok(RVimConfig {
                    loc: Default::default(),
                    theme,
                    font,
                    font_size,
                    window,
                    load_file: None,
                    wrap,
                    linenr,
                })
            } else {
                Ok(RVimConfig::default())
            }
        } else {
            Ok(RVimConfig::default())
        }
    }
}

fn parse_wrap(txt: &str) -> TextWrap {
    let txt = txt.to_lowercase();
    if txt == "shift" {
        TextWrap::Shift
    } else if txt == "hard" {
        TextWrap::Hard
    } else if txt.starts_with("word(") && txt.ends_with(")") {
        let n = &txt[5..txt.len() - 1];
        let n = n.parse::<u16>().unwrap_or(8);
        TextWrap::Word(n)
    } else {
        TextWrap::default()
    }
}
