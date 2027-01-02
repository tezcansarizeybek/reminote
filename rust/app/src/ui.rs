//! Parts the screens share.
use crate::{
    language,
    plan::dates::{self, add, add_months},
    session::Account,
};
use chrono::{Datelike, NaiveDate, NaiveTime};
use dioxus::{html::NamedKey, prelude::*};

/// Lucide's drawings (see THIRD-PARTY-NOTICES).
pub mod icon {
    pub const PLUS: &str = "M5 12h14M12 5v14";
    pub const CLOSE: &str = "M18 6 6 18M6 6l12 12";
    pub const BELL: &str = "M10.268 21a2 2 0 0 0 3.464 0M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326";
    pub const REPEAT: &str =
        "m17 2 4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3";
    pub const GIFT: &str = "M12 7v14M20 11v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8M7.5 7a1 1 0 0 1 0-5A4.8 8 0 0 1 12 7a4.8 8 0 0 1 4.5-5 1 1 0 0 1 0 5M4 7h16a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1z";
    pub const CALENDAR: &str = "M8 2v3M16 2v3M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 9h18";
    pub const TODO: &str = "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM16 9l-5.5 5.5L8 12";
    pub const FLAG: &str = "M4 22V4a1 1 0 0 1 .4-.8A6 6 0 0 1 8 2c3 0 5 2 7.333 2q2 0 3.067-.8A1 1 0 0 1 20 4v10a1 1 0 0 1-.4.8A6 6 0 0 1 16 16c-3 0-5-2-8-2a6 6 0 0 0-4 1.528";
    pub const FOLDER: &str = "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z";
    pub const BACK: &str = "m12 19-7-7 7-7M19 12H5";
    pub const EDIT: &str = "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497zM15 5l4 4";
    pub const PIN: &str = "M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z";
    pub const KANBAN: &str = "M5 3v14M12 3v8M19 3v18";
    pub const TREE: &str = "M8 5h13M13 12h8M13 19h8M3 10a2 2 0 0 0 2 2h3M3 5v12a2 2 0 0 0 2 2h3";
    pub const TIMER: &str = "M10 2h4M12 14l3-3M4 14a8 8 0 1 0 16 0a8 8 0 1 0-16 0";
    pub const PLAY: &str =
        "M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z";
    pub const STOP: &str =
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z";
    pub const CART: &str = "M2.05 2.05l1.099-.028a1 1 0 0 1 1.008.815l2.69 14.347A1 1 0 0 0 7.83 18H18M4.563 5h16.435a1 1 0 0 1 .981 1.204l-1.026 6.226A2 2 0 0 1 18.962 14H6.25M16 20a2 2 0 1 0 4 0a2 2 0 1 0-4 0M6 20a2 2 0 1 0 4 0a2 2 0 1 0-4 0";
    pub const FRIDGE: &str =
        "M5 6a4 4 0 0 1 4-4h6a4 4 0 0 1 4 4v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2zM5 10h14M15 7v6";
    pub const WALLET: &str = "M19 7V4a1 1 0 0 0-1-1H5a2 2 0 0 0 0 4h15a1 1 0 0 1 1 1v4h-3a2 2 0 0 0 0 4h3a1 1 0 0 0 1-1v-2a1 1 0 0 0-1-1M3 5v14a2 2 0 0 0 2 2h15a1 1 0 0 0 1-1v-4";
    pub const HABIT: &str = "M8 2v3M16 2v3M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 9h18M9 15l2 2 4-4";
    pub const TRASH: &str = "M10 11v6M14 11v6M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2";
    pub const CHART: &str = "M21 12c.552 0 1.005-.449.95-.998a10 10 0 0 0-8.953-8.951c-.55-.055-.998.398-.998.95v8a1 1 0 0 0 1 1zM21.21 15.89A10 10 0 1 1 8 2.83";
    pub const COINS: &str = "M13.744 17.736a6 6 0 1 1-7.48-7.48M15 6h1v4M6.134 14.768l.866-.5 2 3.464M10 8a6 6 0 1 0 12 0a6 6 0 1 0-12 0";
    pub const FLAME: &str = "M12 3q1 4 4 6.5t3 5.5a1 1 0 0 1-14 0 5 5 0 0 1 1-3 1 1 0 0 0 5 0c0-2-1.5-3-1.5-5q0-2 2.5-4";
    pub const USERS: &str = "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M16 3.128a4 4 0 0 1 0 7.744M22 21v-2a4 4 0 0 0-3-3.87M5 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0";
    pub const COMMENT: &str = "M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z";
    pub const AT: &str =
        "M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8";
    pub const HOURGLASS: &str = "M5 22h14M5 2h14M17 22v-4.172a2 2 0 0 0-.586-1.414L12 12l-4.414 4.414A2 2 0 0 0 7 17.828V22M7 2v4.172a2 2 0 0 0 .586 1.414L12 12l4.414-4.414A2 2 0 0 0 17 6.172V2";
    pub const CHECK: &str = "M20 6 9 17l-5-5";
    pub const HOUSE: &str = "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
    pub const NOTE: &str = "M21 9a2.4 2.4 0 0 0-.706-1.706l-3.588-3.588A2.4 2.4 0 0 0 15 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2zM15 3v5a1 1 0 0 0 1 1h5";
    pub const BOOK: &str = "M12 5v16M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2 5 5 0 0 1 4-2z";
    pub const UTENSILS: &str = "M3 2v7c0 1.1.9 2 2 2h4a2 2 0 0 0 2-2V2M7 2v20M21 15V2a5 5 0 0 0-5 5v6c0 1.1.9 2 2 2zm0 0v7";
    pub const GRID: &str = "M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H15a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H15a1 1 0 0 1-1-1V15a1 1 0 0 1 1-1zM4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V15a1 1 0 0 1 1-1z";
    pub const CODE: &str = "M16 18l6-6-6-6M8 6l-6 6 6 6";
    pub const SKIP: &str = "M21 4v16M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z";
    pub const RESET: &str = "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5";
    pub const PAUSE: &str = "M15 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H15a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM6 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z";
    pub const COPY: &str = "M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2zM4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2";
    pub const COMMAND: &str =
        "M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3";
    pub const MONITOR: &str = "M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM8 21L16 21M12 17L12 21";
    pub const FILM: &str = "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM7 3v18M3 7.5h4M3 12h18M3 16.5h4M17 3v18M17 7.5h4M17 16.5h4";
    pub const IMAGE: &str = "M16 5h6M19 2v6M21 11.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h7.5M21 15l-3.086-3.086a2 2 0 0 0-2.828 0L6 21M7 9a2 2 0 1 0 4 0a2 2 0 1 0-4 0";
    pub const PALETTE: &str = "M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8zM13 6.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0-1 0M17 10.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0-1 0M6 12.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0-1 0M8 7.5a0.5 0.5 0 1 0 1 0a0.5 0.5 0 1 0-1 0";
    pub const FISH: &str = "M6.5 12c.94-3.46 4.94-6 8.5-6s6.06 2.54 7 6c-.94 3.47-3.44 6-7 6s-7.56-2.53-8.5-6M18 12v.5M16 17.93a9.77 9.77 0 0 1 0-11.86M7 10.67C7 8 5.58 5.97 2.73 5.5c-1 1.5-1 5 .23 6.5-1.24 1.5-1.24 5-.23 6.5C5.58 18.03 7 16 7 13.33M10.46 7.26C10.2 5.88 9.17 4.24 8 3h5.8a2 2 0 0 1 1.98 1.67l.23 1.4M16.01 17.93l-.23 1.4A2 2 0 0 1 13.8 21H9.5a5.96 5.96 0 0 0 1.49-3.98";
    pub const BABY: &str = "M10 16c.5.3 1.2.5 2 .5s1.5-.2 2-.5M15 12h.01M19.38 6.813A9 9 0 0 1 20.8 10.2a2 2 0 0 1 0 3.6 9 9 0 0 1-17.6 0 2 2 0 0 1 0-3.6A9 9 0 0 1 12 3c2 0 3.5 1.1 3.5 2.5s-.9 2.5-2 2.5c-.8 0-1.5-.4-1.5-1M9 12h.01";
    pub const SEARCH: &str = "M21 21l-4.34-4.34M3 11a8 8 0 1 0 16 0a8 8 0 1 0-16 0";
    pub const SCISSORS: &str = "M3 6a3 3 0 1 0 6 0a3 3 0 1 0-6 0M8.12 8.12 12 12M20 4 8.12 15.88M3 18a3 3 0 1 0 6 0a3 3 0 1 0-6 0M14.8 14.8 20 20";
    pub const UNDO: &str = "M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11";
    pub const REDO: &str = "M15 14l5-5-5-5M20 9H9.5A5.5 5.5 0 0 0 4 14.5 5.5 5.5 0 0 0 9.5 20H13";
    pub const LINK: &str = "M11 6l1.5-1.5a5 5 0 0 1 8.415 3.51A5 5 0 0 1 19.5 11.5L18 13M13 18l-1.5 1.5a5 5 0 0 1-8.415-3.51A5 5 0 0 1 4.5 12.5L6 11M9 15l6-6";
    pub const EYE_OFF: &str = "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49M14.084 14.158a3 3 0 0 1-4.242-4.242M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143M2 2l20 20";
    pub const MENU: &str = "M4 5h16M4 12h16M4 19h16";
    pub const LIST_CHECKS: &str = "M13 5h8M13 12h8M13 19h8M3 17l2 2 4-4M3 7l2 2 4-4";
    pub const MINUS: &str = "M5 12h14";
    pub const CLOUD: &str = "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9";
    pub const CLOUD_SUN: &str = "M12 2v2M4.93 4.93l1.41 1.41M20 12h2M19.07 4.93l-1.41 1.41M15.947 12.65a4 4 0 0 0-5.925-4.128M13 22H7a5 5 0 1 1 4.9-6H13a3 3 0 0 1 0 6";
    pub const MOON: &str = "M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401";
    pub const FOG: &str =
        "M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242M16 17H7M17 21H9";
    pub const DRIZZLE: &str = "M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242M8 19v1M8 14v1M16 19v1M16 14v1M12 21v1M12 16v1";
    pub const RAIN: &str =
        "M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242M16 14v6M8 14v6M12 16v6";
    pub const SNOW: &str = "M10 20l-1.25-2.5L6 18M10 4 8.75 6.5 6 6M14 20l1.25-2.5L18 18M14 4l1.25 2.5L18 6M17 21l-3-6h-4M17 3l-3 6 1.5 3M2 12h6.5L10 9M20 10l-1.5 2 1.5 2M22 12h-6.5L14 15M4 10l1.5 2L4 14M7 21l3-6-1.5-3M7 3l3 6h4";
    pub const STORM: &str =
        "M6 16.326A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 .5 8.973M13 12l-3 5h4l-3 5";
    pub const MAP_PIN: &str = "M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0M9 10a3 3 0 1 0 6 0a3 3 0 1 0-6 0";
    pub const GLASS: &str = "M5.116 4.104A1 1 0 0 1 6.11 3h11.78a1 1 0 0 1 .994 1.105L17.19 20.21A2 2 0 0 1 15.2 22H8.8a2 2 0 0 1-2-1.79zM6 12a5 5 0 0 1 6 0 5 5 0 0 0 6 0";
    pub const DICE: &str = "M4 10h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2zM17.92 14l3.5-3.5a2.24 2.24 0 0 0 0-3l-5-4.92a2.24 2.24 0 0 0-3 0L10 6M6 18h.01M10 14h.01M15 6h.01M18 9h.01";
    pub const FORWARD: &str = "M5 12h14M12 5l7 7-7 7";
    pub const BARCODE: &str = "M3 5v14M8 5v14M12 5v14M17 5v14M21 5v14";
    pub const MICROPHONE: &str =
        "M12 19v3M19 10v2a7 7 0 0 1-14 0v-2M12 2a3 3 0 0 1 3 3v7a3 3 0 0 1-6 0V5a3 3 0 0 1 3-3";
    pub const CAMERA: &str = "M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3zM9 13a3 3 0 1 0 6 0a3 3 0 1 0-6 0";
    pub const SCAN_TEXT: &str = "M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2M7 8h8M7 12h10M7 16h6";
    pub const BATTERY: &str = "M22 11v2M4 6h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2M6 10v4M10 10v4";
    pub const GEAR: &str = "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0";
    pub const LOCK: &str = "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-14a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM7 11V7a5 5 0 0 1 10 0v4";
    pub const SHIELD: &str = "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1zM9 12l2 2 4-4";
    pub const SAVE: &str = "M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7M7 3v4a1 1 0 0 0 1 1h7";
    pub const DOWNLOAD: &str = "M12 15V3M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5";
    pub const UPLOAD: &str = "M12 3v12M17 8l-5-5-5 5M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4";
    pub const CHEVRON: &str = "M9 18l6-6-6-6";
    pub const FILE: &str = "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2zM14 2v5a1 1 0 0 0 1 1h5M10 9H8M16 13H8M16 17H8";
    pub const USER: &str = "M17.925 20.056a6 6 0 0 0-11.851.001M8 11a4 4 0 1 0 8 0a4 4 0 1 0-8 0M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0";
    pub const LAYOUT: &str = "M4 3h16a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-16a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM4 14h7a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM17 14h3a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z";
    pub const HISTORY: &str =
        "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5M12 7v5l4 2";
    pub const CLIP: &str = "M16 6l-8.414 8.586a2 2 0 0 0 2.829 2.829l8.414-8.586a4 4 0 1 0-5.657-5.657l-8.379 8.551a6 6 0 1 0 8.485 8.485l8.379-8.551";
    pub const MORE: &str = "M11 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M18 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M4 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0";
    pub const FOLDER_PLUS: &str = "M12 10v6M9 13h6M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z";
    pub const FILE_PLUS: &str = "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2zM14 2v5a1 1 0 0 0 1 1h5M9 15h6M12 18v-6";
    pub const OVERVIEW: &str = "M4 3h5a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1zM15 3h5a1 1 0 0 1 1 1v3a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1zM15 12h5a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1zM4 16h5a1 1 0 0 1 1 1v3a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z";
    pub const SUN: &str = "M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41";
    pub const RESIZE: &str = "M18 8l4 4-4 4M2 12h20M6 8l-4 4 4 4";
    pub const GLOBE: &str = "M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20M2 12h20";
}
#[component]
pub fn Icon(d: &'static str) -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
            path { d }
        }
    }
}
/// A button that opens a list to choose from: the renderer has no `select` of its own yet.
#[component]
pub fn Choice(
    label: String,
    options: Vec<(String, String)>,
    value: String,
    onchoose: EventHandler<String>,
) -> Element {
    let mut open = use_signal(|| false);
    let name = options.iter().find(|o| o.0 == value).map_or("", |o| &o.1);
    rsx! {
        div { class: "choice menu",
            span { "{label}" }
            button { class: "btn", r#type: "button", aria_expanded: open(), onclick: move |_| open.toggle(), "{name}" }
            if open() {
                div { class: "menu-list",
                    for (key, name) in options.clone() {
                        button { key: "{key}", r#type: "button", class: if key == value { "on" }, lang: "{key}",
                            onclick: { let key = key.clone(); move |_| { open.set(false); onchoose(key.clone()); } },
                            "{name}"
                        }
                    }
                }
            }
        }
    }
}
/// Who sees a record: only me, or the members of a space. Not shown to someone without a space for such records.
#[component]
pub fn Who(coll: &'static str, value: Signal<Option<String>>) -> Element {
    let account = use_context::<Account>();
    let spaces = account
        .client()
        .spaces()
        .into_iter()
        .filter(|s| s.takes(coll));
    let spaces: Vec<_> = spaces.map(|s| (s.id, s.name)).collect();
    if spaces.is_empty() {
        return rsx! {};
    }
    let options: Vec<_> = std::iter::once((String::new(), language::t("sharing.yalnizca_ben")))
        .chain(spaces)
        .collect();
    rsx! {
        Choice { label: language::t("sharing.kimler_gorsun"), value: value().unwrap_or_default(), options,
            onchoose: move |s: String| value.set(Some(s).filter(|s| !s.is_empty())) }
    }
}
/// The space a record is in, if it is shared.
#[component]
pub fn Shared(space: Option<String>) -> Element {
    let account = use_context::<Account>();
    let name = space
        .and_then(|id| account.client().spaces().into_iter().find(|s| s.id == id))
        .map(|s| s.name);
    rsx! {
        if let Some(name) = name { span { class: "space-badge", title: language::with("sharing.ortak_alan", &name), Icon { d: icon::USERS } span { "{name}" } } }
    }
}
const COLORS: [(&str, &str); 11] = [
    ("default", "colors.varsayilan"),
    ("red", "colors.kirmizi"),
    ("orange", "colors.turuncu"),
    ("yellow", "colors.sari"),
    ("green", "colors.yesil"),
    ("teal", "colors.camgobegi"),
    ("blue", "colors.mavi"),
    ("purple", "colors.mor"),
    ("pink", "colors.pembe"),
    ("brown", "colors.kahverengi"),
    ("gray", "colors.gri"),
];
/// The class that gives a part its colour.
pub fn color_class(color: &str) -> String {
    let known = COLORS.iter().any(|c| c.0 == color && c.0 != "default");
    if known {
        format!("note-c-{color}")
    } else {
        String::new()
    }
}
#[component]
pub fn Swatches(value: Signal<String>) -> Element {
    rsx! {
        p { class: "opts-label", {language::t("colors.renk")} }
        div { class: "colors tints", role: "group",
            for (color, name) in COLORS {
                button { key: "{color}", r#type: "button", class: if value() == color { format!("{} on", color_class(color)) } else { color_class(color) },
                    title: language::t(name), aria_label: language::t(name), aria_pressed: value() == color, onclick: move |_| value.set(color.into()) }
            }
        }
    }
}
/// A sign for a record: typed, or one of these.
#[component]
pub fn Sign(value: Signal<String>, signs: Vec<&'static str>) -> Element {
    rsx! {
        div { class: "field", {language::t("habits.simge")}
            div { class: "habit-emoji-row",
                input { r#type: "text", class: "habit-emoji-input", aria_label: language::t("habits.simge"), value: "{value}", oninput: move |e| value.set(e.value().chars().take(8).collect()) }
                for sign in signs { button { key: "{sign}", r#type: "button", class: "habit-emoji-pick", onclick: move |_| value.set(sign.into()), "{sign}" } }
            }
        }
    }
}
/// A labelled line of a form.
#[component]
pub fn Field(
    label: String,
    value: Signal<String>,
    #[props(default)] hint: String,
    #[props(default)] bad: bool,
) -> Element {
    rsx! {
        label { class: if bad { "field bad" } else { "field" }, "{label}" Line { value: value(), hint, oninput: move |v| value.set(v) } }
    }
}
/// A box to tick.
#[component]
pub fn Check(
    label: String,
    on: bool,
    #[props(default)] disabled: bool,
    onchange: EventHandler<bool>,
) -> Element {
    rsx! { label { class: "check-row", input { r#type: "checkbox", checked: on, disabled, oninput: move |e| onchange(e.checked()) } " {label}" } }
}
/// What is done with a form: delete, leave or save it.
#[component]
pub fn FormFoot(
    #[props(default)] bad: bool,
    onsave: EventHandler<()>,
    onclose: EventHandler<()>,
    #[props(default)] onremove: Option<EventHandler<()>>,
) -> Element {
    rsx! {
        div { class: "row foot",
            if let Some(remove) = onremove { button { class: "btn danger", r#type: "button", onclick: move |_| { remove(()); onclose(()) }, {language::t("notes.sil")} } }
            span { class: "spacer" }
            button { class: "btn", r#type: "button", onclick: move |_| onclose(()), {language::t("ai.vazgec")} }
            button { class: "btn primary", r#type: "button", disabled: bad, onclick: move |_| onsave(()), {language::t("ai.kaydet")} }
        }
    }
}
/// A screen with nothing on it yet.
#[component]
pub fn Empty(d: &'static str, text: String) -> Element {
    rsx! { div { class: "empty", Icon { d } p { "{text}" } } }
}
/// Something over the screen that has to be dealt with first.
#[component]
pub fn Sheet(
    title: String,
    #[props(default)] class: String,
    onclose: EventHandler<()>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "sheet-back", onclick: move |_| onclose(()),
            div { class: "sheet {class}", role: "dialog", aria_label: "{title}", onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| if e.key() == Key::Named(NamedKey::Escape) { onclose(()) },
                header {
                    h2 { "{title}" }
                    button { class: "icon-btn", r#type: "button", aria_label: language::t("create.kapat"), onclick: move |_| onclose(()), Icon { d: icon::CLOSE } }
                }
                {children}
            }
        }
    }
}
/// A browser gives the keyboard only to what is shown already, and hears of a new part before its surroundings change.
async fn appeared() {
    if cfg!(target_arch = "wasm32") {
        crate::platform::sleep(std::time::Duration::from_millis(20)).await;
    }
}
/// One line to write in. The renderer draws no `placeholder` of its own yet, so it is drawn over the empty line.
#[component]
pub fn Line(
    value: String,
    hint: String,
    oninput: EventHandler<String>,
    #[props(default)] onenter: EventHandler<()>,
    /// Ready to be written in when it appears.
    #[props(default)]
    first: bool,
) -> Element {
    let empty = value.is_empty() && cfg!(not(target_arch = "wasm32"));
    rsx! {
        div { class: "line",
            input {
                r#type: "text", onmounted: move |e| async move { if first { appeared().await; let _ = e.set_focus(true).await; } }, value: "{value}", placeholder: "{hint}", aria_label: "{hint}", oninput: move |e| oninput(e.value()),
                onkeydown: move |e| if e.key() == Key::Named(NamedKey::Enter) { e.prevent_default(); onenter(()) },
            }
            if empty { span { class: "ghost", "aria-hidden": "true", "{hint}" } }
        }
    }
}
/// A question before something that cannot be taken back easily.
#[component]
pub fn Ask(text: String, yes: String, onanswer: EventHandler<bool>) -> Element {
    rsx! {
        div { class: "sheet-back", onclick: move |_| onanswer(false),
            div { class: "sheet ask", role: "alertdialog", aria_label: "{text}", onclick: move |e| e.stop_propagation(),
                p { "{text}" }
                div { class: "row foot",
                    span { class: "spacer" }
                    button { class: "btn", r#type: "button", onclick: move |_| onanswer(false), {language::t("ai.vazgec")} }
                    button { class: "btn danger", r#type: "button", onclick: move |_| onanswer(true), "{yes}" }
                }
            }
        }
    }
}
/// What is being dragged, if anything. Done with plain mouse events: the renderer has no dragging of its own.
#[derive(Clone, Copy)]
pub struct Held {
    id: Signal<Option<String>>,
    /// What lies under it.
    over: Signal<String>,
    /// It was just put down. The renderer takes that for a click on what lies there, a browser does not.
    dropped: Signal<bool>,
}
impl Held {
    pub fn new() -> Self {
        Self {
            id: Signal::new(None),
            over: Signal::new(String::new()),
            dropped: Signal::new(false),
        }
    }
    pub fn take_up(mut self, e: &MouseEvent, id: &str) {
        // Otherwise what lies around it lets go of everything.
        e.stop_propagation();
        self.dropped.set(false);
        self.id.set(Some(id.into()));
        self.over.set(String::new());
    }
    /// The pointer is over a place where it can be put.
    pub fn pass(mut self, place: &str) {
        if self.id.peek().is_some() && *self.over.peek() != place {
            self.over.set(place.into());
        }
    }
    /// What is put here; nothing when it never left its own place.
    pub fn put(mut self, place: &str) -> Option<String> {
        let moved = *self.over.peek() == place;
        let held = self.id.take().filter(|_| moved);
        self.dropped.set(held.is_some());
        held
    }
    /// The button went down beside everything that can be moved.
    pub fn press(mut self) {
        self.dropped.set(false);
        self.let_go();
    }
    /// A click that is meant as one.
    pub fn is_click(self) -> bool {
        !*self.dropped.peek()
    }
    pub fn let_go(mut self) {
        if self.id.peek().is_some() {
            self.id.set(None);
        }
    }
    pub fn holds(self, id: &str) -> bool {
        self.id.read().as_deref() == Some(id) && !self.over.read().is_empty()
    }
    pub fn is_over(self, place: &str) -> bool {
        self.id.read().is_some() && *self.over.read() == place
    }
}
/// Picks a day from a small month.
#[component]
pub fn DayField(
    label: String,
    value: Option<NaiveDate>,
    onchoose: EventHandler<Option<NaiveDate>>,
) -> Element {
    let mut shown = use_signal(|| None::<NaiveDate>);
    let text = value.map_or_else(|| language::t("tasks.tarihsiz"), language::plain_day);
    let start = value.unwrap_or_else(dates::today);
    rsx! {
        div { class: "choice menu",
            span { "{label}" }
            button { class: "btn", r#type: "button", aria_expanded: shown().is_some(),
                onclick: move |_| { let now = shown(); shown.set(if now.is_some() { None } else { Some(start) }) }, Icon { d: icon::CALENDAR } "{text}"
            }
            if let Some(month) = shown() {
                div { class: "menu-list days",
                    div { class: "row between",
                        button { class: "icon-btn", r#type: "button", aria_label: language::t("calendar.onceki"), onclick: move |_| shown.set(Some(add_months(month, -1, 1))), "‹" }
                        b { {language::month_name(month)} }
                        input { r#type: "text", class: "year", aria_label: language::month(month), value: "{month.year()}",
                            oninput: move |e| if let Some(day) = e.value().trim().parse().ok().filter(|y| (1900..2200).contains(y)).and_then(|y| NaiveDate::from_ymd_opt(y, month.month(), 1)) { shown.set(Some(day)) } }
                        button { class: "icon-btn", r#type: "button", aria_label: language::t("calendar.sonraki"), onclick: move |_| shown.set(Some(add_months(month, 1, 1))), "›" }
                    }
                    div { class: "day-grid",
                        for n in 0..7 { span { {language::weekday(add(dates::start_of_week(month, language::week_start()), n))} } }
                        for d in dates::month_grid(month, language::week_start()) {
                            button { key: "{d}", r#type: "button",
                                class: if Some(d) == value { "on" } else if d == dates::today() { "today" } else if d.month() != month.month() { "out" },
                                onclick: move |_| { shown.set(None); onchoose(Some(d)); },
                                "{d.day()}"
                            }
                        }
                    }
                    button { class: "link", r#type: "button", onclick: move |_| { shown.set(None); onchoose(None); }, {language::t("tasks.tarihsiz")} }
                }
            }
        }
    }
}
/// "1,5" or "1.5"; None for what is no number. Nothing written is nothing: `Some(None)`.
pub fn read_number(text: &str) -> Option<Option<f64>> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Some(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.)
        .map(Some)
}
/// "9", "9:30", "0930" or "9.30"
pub fn read_time(text: &str) -> Option<NaiveTime> {
    let text = text.trim();
    let (hour, minute) = match text.split_once([':', '.']) {
        Some(parts) => parts,
        None if text.len() > 2 => text.split_at_checked(text.len() - 2)?,
        None => (text, "0"),
    };
    NaiveTime::from_hms_opt(hour.parse().ok()?, minute.parse().ok()?, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times() {
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0);
        assert_eq!(
            ["9", "9:30", " 0930 ", "21.05"].map(read_time),
            [at(9, 0), at(9, 30), at(9, 30), at(21, 5)]
        );
        assert_eq!(["", "25", "9:61", "şimdi", "é30"].map(read_time), [None; 5]);
    }
}
