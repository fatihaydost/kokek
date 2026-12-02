#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

//! Offline multi-stage zero-skew training pipeline for `kokek-norm` (`norm.kkn1`).
//!
//! Stages:
//! 1. Single-pass streaming `S0` unigrams + `CasingRole`, `S1` Kneser-Ney entropy-pruned bigrams,
//!    `S3` foreign-keep & canonical mixed-case brands/acronyms, `S5` consonant-skeleton index,
//!    and `S6` frequency-validated split/merge tables.
//! 2. `S2` 8-state char-harmony averaged perceptron using `kokek_norm::char_harmony` hooks.
//! 3. `S4` Beam-8 contextual deasciifier structured MIRA/averaged perceptron using
//!    `kokek_norm::deasciify` hooks (strictly matching raw `next1_lower` inference contract).
//! 4. `S7` Beam-10 Semi-Markov span normalizer structured MIRA/averaged perceptron using
//!    `kokek_norm::span_norm` hooks (strictly matching decoded `prev2/prev1` + raw `next1_lower`).
//! 5. Unquantized intermediate serialization (`norm_model.raw` outside git repo), deterministic
//!    `KKN1` compilation via `kokek_compiler::kkn1`, `f32 vs i16` quantization fidelity audit,
//!    and strictly dev-only evaluation (`dev_fw2.txt` + `TrMor2018` `b % 10 == 8`).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use kokek_compiler::hash::{Sha256, hex_sha256, sha256};
use kokek_compiler::kkn1::{
    BigramInput, CHAR_TRANSITION_COUNT, Kkn1BuildInput, MAX_SKELETON_TARGETS, UnigramInput,
    build_kkn1_bytes, verify_kkn1_bytes,
};
use kokek_core::lexicon::CompiledLexicon;
use kokek_core::phonology::{ascii_katla, kucult};
use kokek_core::{AnalysisMode, Analyzer, CacheConfig, Pos};
use kokek_norm::Normalizer;
use kokek_norm::char_harmony::{
    char_harmony_state, decode_oov_harmony, extract_char_features, feature_lower_char,
    first_vowel_position,
};
use kokek_norm::circumflex::strip_circumflex;
use kokek_norm::deasciify::{
    DEASC_DENSE_DIM, DeascCandidate, DeasciifyOptions, extract_deasc_dense_features,
    extract_deasc_sparse_features, generate_deasc_candidates,
};
use kokek_norm::kkn1::{
    CHAR_HARMONY_STATES, CHAR_SCHEMA_HASH, CasingRole, DEASC_SCHEMA_HASH, NORM_SCHEMA_HASH,
    NormalizationModel, fnv1a_64,
};
use kokek_norm::protect::{TokenClass, scan_protected_tokens};
use kokek_norm::span_norm::{
    LatticeArc, NORM_DENSE_DIM, NormalizeOptions, build_sentence_lattice, consonant_skeleton,
    extract_norm_dense_features, extract_norm_sparse_features,
};

/// Hardcoded SHA-256 of the locked `#Turki$hTweets` evaluation corpus (`data.txt`).
pub const FORBIDDEN_TWEETS_SHA256: &str =
    "0219f29df6606b3069a85a67866dd7c786b03ab995dfa826dcaa38949ecda515";

const RAW_MAGIC: [u8; 4] = *b"KKNR";
const RAW_VERSION: u32 = 1;
const MAX_KKN1_RAW_BYTES: usize = 11_500_000;
const DEFAULT_SEED: u64 = 20_261_201;
const DEFAULT_KN_DISCOUNT: f64 = 0.75;
const DEFAULT_BI_MISSING_PENALTY: f32 = -1.25;

/// Default warm-start dense weights matching `kokek_norm::deasciify::DEFAULT_DEASC_DENSE`.
const INIT_DEASC_DENSE: [f32; DEASC_DENSE_DIM] = [
    3.5, 1.2, 1.0, 0.25, 0.25, 0.15, 2.5, 0.75, 0.45, -0.12, 2.4, 0.6, 0.7, 1.1, 0.35, 0.18, 1.0,
    -0.35, -0.25, 0.35, 0.65, 1.35, 1.80,
];

/// Default warm-start dense weights for `S7` span-lattice normalizer (`NORM_DENSE_DIM = 28`).
const INIT_NORM_DENSE: [f32; NORM_DENSE_DIM] = [
    3.00, 1.00, 0.85, 0.25, 0.25, 0.75, 0.25, 1.10, 0.35, 1.75, 0.70, 0.50, 1.50, 1.80, 0.65,
    -0.25, 1.40, 1.20, 1.10, -0.55, -4.20, -0.75, 0.35, 0.75, 0.90, 1.40, 1.50, -0.06,
];

/// High-frequency Turkish function/stop words tagged `CasingRole::FLAG_STOPWORD`.
const TURKISH_STOPWORDS: &[&str] = &[
    "ve",
    "bir",
    "bu",
    "da",
    "de",
    "için",
    "ile",
    "olarak",
    "daha",
    "çok",
    "en",
    "her",
    "o",
    "ne",
    "gibi",
    "ama",
    "kadar",
    "var",
    "olan",
    "sonra",
    "ya",
    "veya",
    "ise",
    "ki",
    "ancak",
    "fakat",
    "çünkü",
    "hem",
    "mi",
    "mı",
    "mu",
    "mü",
    "ben",
    "sen",
    "biz",
    "siz",
    "onlar",
    "şu",
    "bana",
    "sana",
    "ona",
    "bize",
    "size",
    "bunu",
    "şunu",
    "onu",
    "bunun",
    "onun",
    "bunlar",
    "değil",
    "yok",
    "hiç",
    "bazı",
    "tüm",
    "bütün",
    "diğer",
    "başka",
    "aynı",
    "kendi",
    "şey",
    "zaman",
    "gün",
    "yıl",
    "önce",
    "şimdi",
    "artık",
    "hala",
    "hâlâ",
    "yine",
    "tekrar",
    "sadece",
    "yalnızca",
    "hatta",
    "bile",
    "belki",
    "zaten",
    "aslında",
    "bence",
    "yani",
    "mesela",
    "örneğin",
    "nasıl",
    "neden",
    "niçin",
    "niye",
    "kim",
    "nerede",
    "nereye",
    "nereden",
    "hangi",
    "kaç",
    "evet",
    "hayır",
    "tamam",
    "peki",
    "lütfen",
    "göre",
    "karşı",
    "doğru",
    "üzere",
    "dolayı",
    "rağmen",
    "birlikte",
    "beraber",
    "arasında",
    "içinde",
    "üzerinde",
    "altında",
    "yanında",
    "oldu",
    "olur",
    "olmak",
    "etmek",
    "yapmak",
    "gelmek",
    "gitmek",
    "vermek",
    "almak",
    "demek",
    "biri",
    "birkaç",
    "birçok",
    "biraz",
    "hiçbir",
    "herhangi",
    "herkes",
    "kimse",
    "burada",
    "orada",
    "şurada",
    "böyle",
    "şöyle",
    "öyle",
    "hep",
    "az",
    "pek",
    "fazla",
    "yüzden",
    "sanki",
    "oysa",
    "halbuki",
    "madem",
    "eğer",
    "şayet",
    "ister",
    "üzere",
    "dışında",
    "hakkında",
];

/// General-domain international/tech foreign words preserved verbatim in Turkish text.
/// Strictly general-domain (zero evaluation-corpus mining).
const SEED_FOREIGN_KEEP: &[&str] = &[
    "account",
    "admin",
    "agile",
    "airpods",
    "album",
    "android",
    "anime",
    "app",
    "apple",
    "application",
    "archive",
    "audio",
    "avatar",
    "baby",
    "backend",
    "backup",
    "beach",
    "beauty",
    "best",
    "beta",
    "bitcoin",
    "black",
    "blog",
    "blogger",
    "blue",
    "bluetooth",
    "book",
    "boss",
    "boutique",
    "brand",
    "bro",
    "brownie",
    "browser",
    "build",
    "burger",
    "business",
    "button",
    "cache",
    "cafe",
    "camera",
    "campus",
    "cappuccino",
    "cardio",
    "casual",
    "center",
    "challenge",
    "channel",
    "chat",
    "chatgpt",
    "check",
    "cheesecake",
    "chef",
    "chrome",
    "city",
    "classic",
    "clean",
    "click",
    "client",
    "clinic",
    "cloud",
    "club",
    "coach",
    "code",
    "coding",
    "coffee",
    "coin",
    "cold",
    "color",
    "comedy",
    "comment",
    "commit",
    "community",
    "company",
    "computer",
    "concept",
    "config",
    "console",
    "consulting",
    "contact",
    "content",
    "control",
    "cookie",
    "cool",
    "copy",
    "core",
    "corner",
    "cosplay",
    "course",
    "cover",
    "craft",
    "crash",
    "create",
    "creative",
    "creator",
    "credit",
    "crossfit",
    "crypto",
    "cupcake",
    "custom",
    "cyber",
    "dance",
    "dark",
    "dashboard",
    "data",
    "database",
    "date",
    "day",
    "dead",
    "deal",
    "debug",
    "deep",
    "default",
    "delete",
    "delivery",
    "demo",
    "deploy",
    "design",
    "designer",
    "desktop",
    "detail",
    "detox",
    "developer",
    "device",
    "digital",
    "direct",
    "discord",
    "discount",
    "disney",
    "display",
    "docker",
    "docs",
    "domain",
    "donut",
    "download",
    "draft",
    "drama",
    "dream",
    "dress",
    "drink",
    "drive",
    "driver",
    "drop",
    "dubbing",
    "easy",
    "ebay",
    "ebook",
    "edit",
    "edition",
    "editor",
    "effect",
    "email",
    "emoji",
    "energy",
    "engine",
    "english",
    "enjoy",
    "enterprise",
    "episode",
    "error",
    "espresso",
    "estate",
    "ethereum",
    "event",
    "excel",
    "exchange",
    "exclusive",
    "experience",
    "expert",
    "export",
    "express",
    "extra",
    "extreme",
    "facebook",
    "factory",
    "fake",
    "family",
    "fan",
    "fantasy",
    "fashion",
    "fast",
    "feature",
    "feed",
    "feedback",
    "feel",
    "festival",
    "file",
    "filter",
    "final",
    "finance",
    "firefox",
    "first",
    "fitness",
    "fix",
    "flash",
    "flat",
    "flex",
    "flight",
    "flow",
    "flutter",
    "focus",
    "folder",
    "follow",
    "follower",
    "food",
    "football",
    "force",
    "forever",
    "form",
    "format",
    "forum",
    "founder",
    "frame",
    "framework",
    "free",
    "freelance",
    "fresh",
    "friday",
    "friend",
    "friends",
    "front",
    "frontend",
    "full",
    "fun",
    "function",
    "future",
    "gadget",
    "galaxy",
    "gallery",
    "game",
    "gamer",
    "games",
    "gaming",
    "garden",
    "gateway",
    "geek",
    "gender",
    "general",
    "genius",
    "gift",
    "girl",
    "girls",
    "github",
    "gitlab",
    "global",
    "gluten",
    "gmail",
    "goal",
    "gold",
    "golden",
    "good",
    "google",
    "gourmet",
    "grade",
    "grand",
    "graph",
    "graphic",
    "great",
    "green",
    "grill",
    "group",
    "growth",
    "guard",
    "guest",
    "guide",
    "guitar",
    "gym",
    "hack",
    "hacker",
    "hair",
    "hall",
    "hand",
    "happy",
    "hard",
    "hardware",
    "hashtag",
    "head",
    "health",
    "heart",
    "heavy",
    "hello",
    "help",
    "hero",
    "hey",
    "high",
    "highlight",
    "history",
    "hit",
    "hobby",
    "holding",
    "holiday",
    "home",
    "honey",
    "hope",
    "horror",
    "host",
    "hosting",
    "hot",
    "hotel",
    "hour",
    "house",
    "hub",
    "human",
    "humor",
    "hybrid",
    "ice",
    "icon",
    "idea",
    "ideal",
    "image",
    "import",
    "inbox",
    "index",
    "indie",
    "industry",
    "info",
    "input",
    "inside",
    "insight",
    "insta",
    "instagram",
    "install",
    "instant",
    "intel",
    "interactive",
    "interface",
    "internal",
    "internet",
    "intro",
    "invest",
    "ios",
    "ipad",
    "iphone",
    "issue",
    "item",
    "jacket",
    "java",
    "javascript",
    "jazz",
    "jeans",
    "jet",
    "job",
    "jobs",
    "join",
    "joke",
    "journal",
    "journey",
    "joy",
    "juice",
    "jump",
    "junior",
    "just",
    "keep",
    "kernel",
    "key",
    "keyboard",
    "keyword",
    "kick",
    "kid",
    "kids",
    "kill",
    "king",
    "kit",
    "kitchen",
    "know",
    "kotlin",
    "kubernetes",
    "label",
    "lab",
    "labs",
    "lady",
    "land",
    "landing",
    "language",
    "laptop",
    "large",
    "last",
    "late",
    "latte",
    "launch",
    "layer",
    "layout",
    "lead",
    "leader",
    "league",
    "learn",
    "learning",
    "leather",
    "left",
    "legacy",
    "legend",
    "lens",
    "less",
    "lesson",
    "letter",
    "level",
    "library",
    "license",
    "life",
    "lifestyle",
    "light",
    "like",
    "likes",
    "limit",
    "line",
    "linear",
    "link",
    "linkedin",
    "linux",
    "list",
    "listen",
    "lite",
    "little",
    "live",
    "load",
    "loader",
    "local",
    "location",
    "lock",
    "log",
    "logic",
    "login",
    "logo",
    "logout",
    "lol",
    "london",
    "long",
    "look",
    "loop",
    "lord",
    "loss",
    "lost",
    "lot",
    "lounge",
    "love",
    "lover",
    "low",
    "lucky",
    "lunch",
    "luxury",
    "mac",
    "macbook",
    "machine",
    "macos",
    "macro",
    "made",
    "magazine",
    "magic",
    "mail",
    "main",
    "major",
    "make",
    "maker",
    "makeup",
    "mall",
    "man",
    "manage",
    "manager",
    "manga",
    "manual",
    "map",
    "margin",
    "market",
    "marketing",
    "master",
    "match",
    "material",
    "matrix",
    "max",
    "media",
    "medium",
    "meet",
    "meeting",
    "mega",
    "member",
    "meme",
    "memory",
    "men",
    "mentor",
    "menu",
    "merge",
    "mesh",
    "message",
    "messenger",
    "meta",
    "metal",
    "method",
    "metric",
    "metro",
    "micro",
    "microsoft",
    "mid",
    "middle",
    "midnight",
    "milk",
    "mind",
    "minecraft",
    "mini",
    "minimal",
    "mint",
    "minus",
    "minute",
    "mirror",
    "miss",
    "mission",
    "mix",
    "mixer",
    "mobile",
    "mocha",
    "mock",
    "mode",
    "model",
    "modem",
    "modern",
    "module",
    "moment",
    "monday",
    "money",
    "mongodb",
    "monitor",
    "monkey",
    "monster",
    "month",
    "mood",
    "moon",
    "more",
    "morning",
    "motion",
    "motor",
    "mount",
    "mouse",
    "move",
    "movie",
    "movies",
    "muffin",
    "multi",
    "music",
    "musical",
    "mute",
    "mysql",
    "mystery",
    "name",
    "nano",
    "nation",
    "native",
    "natural",
    "nature",
    "navy",
    "near",
    "need",
    "neon",
    "nerd",
    "nest",
    "net",
    "netflix",
    "network",
    "neural",
    "never",
    "new",
    "news",
    "newsletter",
    "next",
    "nice",
    "nick",
    "nickname",
    "night",
    "nike",
    "ninja",
    "nintendo",
    "nitro",
    "node",
    "nodejs",
    "noise",
    "nomad",
    "none",
    "noon",
    "nordic",
    "north",
    "note",
    "notebook",
    "notes",
    "notice",
    "notion",
    "novel",
    "now",
    "null",
    "number",
    "nvidia",
    "object",
    "ocean",
    "offer",
    "office",
    "official",
    "offline",
    "oil",
    "okay",
    "old",
    "olive",
    "omega",
    "omg",
    "once",
    "one",
    "onedrive",
    "online",
    "only",
    "open",
    "openai",
    "opera",
    "option",
    "oracle",
    "orange",
    "order",
    "organic",
    "origin",
    "original",
    "oscar",
    "other",
    "out",
    "outdoor",
    "outlet",
    "output",
    "outside",
    "over",
    "owner",
    "pack",
    "package",
    "pad",
    "page",
    "paid",
    "paint",
    "pair",
    "palace",
    "palette",
    "pan",
    "pancake",
    "panda",
    "panel",
    "panic",
    "paper",
    "paradise",
    "park",
    "part",
    "partner",
    "party",
    "pass",
    "passion",
    "password",
    "pasta",
    "patch",
    "path",
    "pattern",
    "pause",
    "pay",
    "payment",
    "paypal",
    "peace",
    "peak",
    "pearl",
    "people",
    "pepper",
    "perfect",
    "performance",
    "period",
    "personal",
    "pet",
    "phase",
    "phone",
    "photo",
    "photoshop",
    "php",
    "piano",
    "pick",
    "picnic",
    "picture",
    "pie",
    "piece",
    "pilates",
    "pilot",
    "pin",
    "pink",
    "pinterest",
    "pipe",
    "pipeline",
    "pirate",
    "pitch",
    "pixel",
    "pizza",
    "place",
    "plain",
    "plan",
    "plane",
    "planet",
    "planner",
    "plant",
    "plastic",
    "plate",
    "platform",
    "platinum",
    "play",
    "player",
    "playlist",
    "playstation",
    "plaza",
    "please",
    "plot",
    "plug",
    "plugin",
    "plus",
    "pocket",
    "pod",
    "podcast",
    "poem",
    "point",
    "poker",
    "pokemon",
    "polar",
    "policy",
    "polish",
    "poll",
    "polo",
    "pool",
    "pop",
    "popular",
    "port",
    "portal",
    "portfolio",
    "post",
    "poster",
    "postgresql",
    "pot",
    "potato",
    "pound",
    "power",
    "powerpoint",
    "practice",
    "premium",
    "prep",
    "present",
    "press",
    "pretty",
    "preview",
    "price",
    "pride",
    "prime",
    "prince",
    "princess",
    "print",
    "printer",
    "priority",
    "privacy",
    "private",
    "prize",
    "pro",
    "problem",
    "process",
    "product",
    "production",
    "profile",
    "profit",
    "program",
    "project",
    "promo",
    "prompt",
    "proof",
    "property",
    "protein",
    "protocol",
    "prototype",
    "proud",
    "provider",
    "proxy",
    "pub",
    "public",
    "publish",
    "pull",
    "pulse",
    "pump",
    "punk",
    "pure",
    "purple",
    "push",
    "puzzle",
    "python",
    "pytorch",
    "quality",
    "quantum",
    "queen",
    "query",
    "quest",
    "question",
    "queue",
    "quick",
    "quiet",
    "quiz",
    "quote",
    "race",
    "racing",
    "radar",
    "radio",
    "radius",
    "rage",
    "raid",
    "rail",
    "rain",
    "rainbow",
    "raise",
    "rally",
    "random",
    "range",
    "rank",
    "ranking",
    "rap",
    "rapid",
    "rare",
    "rate",
    "rating",
    "ratio",
    "raw",
    "ray",
    "react",
    "reaction",
    "read",
    "reader",
    "ready",
    "real",
    "reality",
    "realm",
    "reason",
    "reboot",
    "receipt",
    "recipe",
    "record",
    "recovery",
    "red",
    "reddit",
    "redis",
    "redesign",
    "reduce",
    "reel",
    "reels",
    "ref",
    "reference",
    "refresh",
    "region",
    "register",
    "regular",
    "relax",
    "release",
    "reload",
    "remix",
    "remote",
    "remove",
    "render",
    "rent",
    "repair",
    "repeat",
    "replay",
    "reply",
    "report",
    "repo",
    "request",
    "require",
    "rescue",
    "research",
    "reserve",
    "reset",
    "resident",
    "resize",
    "resolve",
    "resort",
    "resource",
    "respect",
    "response",
    "rest",
    "restaurant",
    "restore",
    "result",
    "resume",
    "retail",
    "retro",
    "return",
    "reveal",
    "revenue",
    "reverse",
    "review",
    "reward",
    "rhythm",
    "ribbon",
    "rice",
    "rich",
    "ride",
    "rider",
    "right",
    "ring",
    "rise",
    "risk",
    "river",
    "road",
    "roast",
    "robot",
    "rock",
    "rocket",
    "role",
    "roll",
    "romance",
    "romantic",
    "roof",
    "room",
    "root",
    "rope",
    "rose",
    "rough",
    "round",
    "route",
    "router",
    "routine",
    "row",
    "royal",
    "ruby",
    "rule",
    "run",
    "runner",
    "running",
    "rush",
    "rust",
    "safe",
    "safety",
    "saga",
    "sail",
    "saint",
    "salad",
    "sale",
    "sales",
    "salon",
    "salt",
    "same",
    "sample",
    "samsung",
    "sand",
    "sandbox",
    "sandwich",
    "santa",
    "sauce",
    "save",
    "scale",
    "scan",
    "scanner",
    "scene",
    "schedule",
    "schema",
    "scheme",
    "school",
    "science",
    "scope",
    "score",
    "scout",
    "scratch",
    "screen",
    "screenshot",
    "script",
    "scroll",
    "scrum",
    "sea",
    "seal",
    "search",
    "season",
    "seat",
    "second",
    "secret",
    "section",
    "sector",
    "secure",
    "security",
    "seed",
    "seek",
    "segment",
    "select",
    "self",
    "selfie",
    "sell",
    "seller",
    "send",
    "senior",
    "sense",
    "sensor",
    "series",
    "serious",
    "serve",
    "server",
    "service",
    "session",
    "set",
    "setting",
    "settings",
    "setup",
    "seven",
    "shade",
    "shadow",
    "shake",
    "shape",
    "share",
    "shark",
    "sharp",
    "sheet",
    "shelf",
    "shell",
    "shield",
    "shift",
    "shine",
    "ship",
    "shirt",
    "shock",
    "shoe",
    "shoes",
    "shoot",
    "shop",
    "shopping",
    "short",
    "shorts",
    "shot",
    "show",
    "showcase",
    "shower",
    "shuffle",
    "side",
    "sign",
    "signal",
    "signature",
    "silent",
    "silk",
    "silver",
    "similar",
    "simple",
    "simpson",
    "simulate",
    "single",
    "sink",
    "sir",
    "sister",
    "site",
    "six",
    "size",
    "skate",
    "sketch",
    "ski",
    "skill",
    "skills",
    "skin",
    "skincare",
    "skip",
    "sky",
    "skype",
    "slack",
    "slam",
    "sleep",
    "slice",
    "slide",
    "slider",
    "slim",
    "slip",
    "slot",
    "slow",
    "small",
    "smart",
    "smartphone",
    "smash",
    "smile",
    "smoke",
    "smooth",
    "snack",
    "snake",
    "snap",
    "snapchat",
    "snapshot",
    "sniper",
    "snow",
    "soap",
    "soccer",
    "social",
    "socket",
    "soda",
    "soft",
    "software",
    "solar",
    "solid",
    "solo",
    "solution",
    "solve",
    "some",
    "song",
    "songs",
    "sonic",
    "sony",
    "soon",
    "sorry",
    "sort",
    "soul",
    "sound",
    "soundcloud",
    "soup",
    "source",
    "south",
    "space",
    "spacex",
    "spam",
    "span",
    "spark",
    "speak",
    "speaker",
    "special",
    "speed",
    "spell",
    "spend",
    "sphere",
    "spice",
    "spicy",
    "spider",
    "spin",
    "spirit",
    "splash",
    "split",
    "spoiler",
    "sponsor",
    "spoon",
    "sport",
    "sports",
    "spot",
    "spotify",
    "spotlight",
    "spray",
    "spread",
    "spring",
    "sprint",
    "spy",
    "squad",
    "square",
    "squash",
    "stable",
    "stack",
    "stadium",
    "staff",
    "stage",
    "stamp",
    "stand",
    "standard",
    "star",
    "starbucks",
    "stars",
    "start",
    "starter",
    "startup",
    "state",
    "static",
    "station",
    "stats",
    "status",
    "stay",
    "steak",
    "steal",
    "steam",
    "steel",
    "step",
    "stereo",
    "stick",
    "sticker",
    "still",
    "stock",
    "stone",
    "stop",
    "storage",
    "store",
    "storm",
    "story",
    "straight",
    "strand",
    "strange",
    "strategy",
    "straw",
    "stream",
    "streamer",
    "streaming",
    "street",
    "strength",
    "stress",
    "stretch",
    "strict",
    "strike",
    "string",
    "strip",
    "stripe",
    "stroke",
    "strong",
    "structure",
    "student",
    "studio",
    "study",
    "stuff",
    "style",
    "stylish",
    "sub",
    "subject",
    "submit",
    "subscribe",
    "subtitle",
    "subtle",
    "subway",
    "success",
    "sugar",
    "suit",
    "suite",
    "sum",
    "summary",
    "summer",
    "summit",
    "sun",
    "sunday",
    "sunny",
    "sunrise",
    "sunset",
    "super",
    "superhero",
    "superstar",
    "supply",
    "support",
    "supreme",
    "sure",
    "surf",
    "surface",
    "surge",
    "surprise",
    "survey",
    "survival",
    "sushi",
    "swan",
    "swap",
    "sweat",
    "sweater",
    "sweet",
    "swift",
    "swim",
    "swing",
    "switch",
    "sword",
    "symbol",
    "symphony",
    "sync",
    "syntax",
    "system",
    "table",
    "tablet",
    "tackle",
    "taco",
    "tag",
    "tail",
    "tailwind",
    "take",
    "tale",
    "talent",
    "talk",
    "tall",
    "tank",
    "tap",
    "tape",
    "target",
    "task",
    "taste",
    "tattoo",
    "taxi",
    "tea",
    "teach",
    "teacher",
    "team",
    "tech",
    "technical",
    "technology",
    "teen",
    "telegram",
    "tell",
    "temp",
    "template",
    "temple",
    "tempo",
    "ten",
    "tender",
    "tennis",
    "tensor",
    "tensorflow",
    "tent",
    "term",
    "terminal",
    "terra",
    "terrace",
    "tesla",
    "test",
    "tester",
    "testing",
    "text",
    "texture",
    "thank",
    "thanks",
    "theater",
    "theme",
    "theory",
    "therapy",
    "thermal",
    "thick",
    "thin",
    "thing",
    "think",
    "third",
    "this",
    "thread",
    "three",
    "thriller",
    "through",
    "throw",
    "thumb",
    "thumbnail",
    "thunder",
    "thursday",
    "ticket",
    "tide",
    "tie",
    "tier",
    "tiger",
    "tight",
    "tiktok",
    "tile",
    "tilt",
    "timber",
    "time",
    "timeline",
    "timer",
    "tiny",
    "tip",
    "tips",
    "tiramisu",
    "tire",
    "title",
    "toast",
    "today",
    "todo",
    "together",
    "toggle",
    "token",
    "tokyo",
    "tolerance",
    "tomato",
    "tomorrow",
    "tone",
    "tonight",
    "too",
    "tool",
    "toolbar",
    "toolkit",
    "tools",
    "top",
    "topic",
    "torch",
    "tornado",
    "torrent",
    "total",
    "touch",
    "tough",
    "tour",
    "tourism",
    "tourist",
    "tournament",
    "tower",
    "town",
    "toy",
    "trace",
    "track",
    "tracker",
    "tracking",
    "trade",
    "trader",
    "trading",
    "traffic",
    "trail",
    "trailer",
    "train",
    "trainer",
    "training",
    "trait",
    "trance",
    "transfer",
    "transform",
    "transit",
    "translate",
    "transport",
    "trap",
    "trash",
    "travel",
    "tray",
    "treasure",
    "treat",
    "tree",
    "trek",
    "trend",
    "trending",
    "trial",
    "triangle",
    "tribe",
    "tribute",
    "trick",
    "trigger",
    "trilogy",
    "trim",
    "trio",
    "trip",
    "triple",
    "troll",
    "trophy",
    "tropical",
    "trouble",
    "truck",
    "true",
    "trunk",
    "trust",
    "truth",
    "try",
    "tube",
    "tuesday",
    "tulip",
    "tumblr",
    "tune",
    "tuner",
    "tunnel",
    "turbo",
    "turf",
    "turn",
    "turtle",
    "tutorial",
    "tweet",
    "twelve",
    "twenty",
    "twice",
    "twilight",
    "twin",
    "twist",
    "twitch",
    "twitter",
    "two",
    "type",
    "typescript",
    "uber",
    "ubuntu",
    "ultimate",
    "ultra",
    "umbrella",
    "unbox",
    "unboxing",
    "under",
    "undo",
    "unicorn",
    "uniform",
    "union",
    "unique",
    "unit",
    "united",
    "unity",
    "universal",
    "universe",
    "unix",
    "unknown",
    "unlimited",
    "unlock",
    "unreal",
    "update",
    "upgrade",
    "upload",
    "upper",
    "ups",
    "urban",
    "usage",
    "use",
    "user",
    "username",
    "utility",
    "vacation",
    "vacuum",
    "valentine",
    "valid",
    "valley",
    "valor",
    "value",
    "vampire",
    "van",
    "vanilla",
    "vapor",
    "variable",
    "variant",
    "vault",
    "vector",
    "vegan",
    "vegas",
    "vehicle",
    "veil",
    "velvet",
    "vendor",
    "venom",
    "venture",
    "venue",
    "verb",
    "verify",
    "version",
    "versus",
    "vertex",
    "vertical",
    "very",
    "vessel",
    "vest",
    "veteran",
    "vibe",
    "vibes",
    "victory",
    "video",
    "view",
    "viewer",
    "viking",
    "villa",
    "village",
    "villain",
    "vine",
    "vintage",
    "vinyl",
    "violet",
    "violin",
    "vip",
    "viral",
    "virtual",
    "virus",
    "visa",
    "vision",
    "visit",
    "visitor",
    "visual",
    "vital",
    "vitamin",
    "vivid",
    "vlog",
    "vlogger",
    "vocal",
    "vodka",
    "voice",
    "void",
    "volcano",
    "volley",
    "volt",
    "volume",
    "vote",
    "voucher",
    "voyage",
    "vue",
    "waffle",
    "wagon",
    "wait",
    "wake",
    "walk",
    "walker",
    "wall",
    "wallet",
    "wallpaper",
    "walnut",
    "wand",
    "wander",
    "want",
    "war",
    "wardrobe",
    "warehouse",
    "warm",
    "warn",
    "warning",
    "warp",
    "warrior",
    "wash",
    "waste",
    "watch",
    "water",
    "watercolor",
    "waterfall",
    "watt",
    "wave",
    "wax",
    "way",
    "weak",
    "wealth",
    "weapon",
    "wear",
    "weather",
    "web",
    "webinar",
    "website",
    "wedding",
    "wednesday",
    "week",
    "weekday",
    "weekend",
    "weekly",
    "weight",
    "weird",
    "welcome",
    "welfare",
    "well",
    "wellness",
    "west",
    "western",
    "wet",
    "whale",
    "what",
    "whatsapp",
    "wheat",
    "wheel",
    "when",
    "where",
    "which",
    "while",
    "whip",
    "whiskey",
    "whisper",
    "white",
    "who",
    "whole",
    "wholesale",
    "why",
    "wicked",
    "wide",
    "widget",
    "width",
    "wifi",
    "wiki",
    "wikipedia",
    "wild",
    "wildlife",
    "will",
    "win",
    "wind",
    "window",
    "windows",
    "wine",
    "wing",
    "winner",
    "winter",
    "wire",
    "wireless",
    "wisdom",
    "wise",
    "wish",
    "wishlist",
    "witch",
    "with",
    "within",
    "without",
    "witness",
    "wizard",
    "wolf",
    "woman",
    "women",
    "wonder",
    "wood",
    "wooden",
    "wool",
    "word",
    "wordpress",
    "words",
    "work",
    "worker",
    "workflow",
    "workout",
    "workshop",
    "workspace",
    "world",
    "worldwide",
    "worm",
    "worry",
    "worth",
    "would",
    "wrap",
    "wrapper",
    "wreck",
    "wrestle",
    "write",
    "writer",
    "writing",
    "wrong",
    "wtf",
    "xbox",
    "xiaomi",
    "xml",
    "yacht",
    "yahoo",
    "yaml",
    "yard",
    "yarn",
    "yeah",
    "year",
    "yellow",
    "yes",
    "yesterday",
    "yield",
    "yoga",
    "yogurt",
    "york",
    "you",
    "young",
    "your",
    "youth",
    "youtube",
    "youtuber",
    "zen",
    "zero",
    "zinc",
    "zip",
    "zodiac",
    "zombie",
    "zone",
    "zoo",
    "zoom",
];

/// Canonical mixed-case brands and safe ALL-CAPS acronyms (none collide with Turkish common words).
const SEED_BRANDS: &[(&str, &str)] = &[
    // Mixed-case global/tech brands
    ("airbnb", "Airbnb"),
    ("airpods", "AirPods"),
    ("appstore", "AppStore"),
    ("chatgpt", "ChatGPT"),
    ("deepseek", "DeepSeek"),
    ("ebay", "eBay"),
    ("fastapi", "FastAPI"),
    ("github", "GitHub"),
    ("gitlab", "GitLab"),
    ("graphql", "GraphQL"),
    ("icloud", "iCloud"),
    ("imac", "iMac"),
    ("ios", "iOS"),
    ("ipad", "iPad"),
    ("iphone", "iPhone"),
    ("ipod", "iPod"),
    ("itunes", "iTunes"),
    ("javascript", "JavaScript"),
    ("kwh", "kWh"),
    ("linkedin", "LinkedIn"),
    ("macbook", "MacBook"),
    ("macos", "macOS"),
    ("mastercard", "MasterCard"),
    ("mediamarkt", "MediaMarkt"),
    ("mongodb", "MongoDB"),
    ("mysql", "MySQL"),
    ("nextjs", "NextJS"),
    ("nodejs", "NodeJS"),
    ("onedrive", "OneDrive"),
    ("oneplus", "OnePlus"),
    ("openai", "OpenAI"),
    ("paypal", "PayPal"),
    ("playstation", "PlayStation"),
    ("postgresql", "PostgreSQL"),
    ("powerpoint", "PowerPoint"),
    ("pytorch", "PyTorch"),
    ("soundcloud", "SoundCloud"),
    ("spacex", "SpaceX"),
    ("tensorflow", "TensorFlow"),
    ("tiktok", "TikTok"),
    ("typescript", "TypeScript"),
    ("vmware", "VMware"),
    ("whatsapp", "WhatsApp"),
    ("wordpress", "WordPress"),
    ("youtube", "YouTube"),
    // Safe Turkish & international ALL-CAPS acronyms (curated; never includes `"yok"` ASCII key)
    ("ab", "AB"),
    ("abb", "ABB"),
    ("abd", "ABD"),
    ("afad", "AFAD"),
    ("akp", "AKP"),
    ("api", "API"),
    ("atm", "ATM"),
    ("bddk", "BDDK"),
    ("bjk", "BJK"),
    ("bm", "BM"),
    ("bmw", "BMW"),
    ("chp", "CHP"),
    ("cpu", "CPU"),
    ("css", "CSS"),
    ("dvd", "DVD"),
    ("eur", "EUR"),
    ("fb", "FB"),
    ("fifa", "FIFA"),
    ("gdp", "GDP"),
    ("gps", "GPS"),
    ("gpu", "GPU"),
    ("gs", "GS"),
    ("hdmi", "HDMI"),
    ("hdp", "HDP"),
    ("html", "HTML"),
    ("http", "HTTP"),
    ("https", "HTTPS"),
    ("iban", "IBAN"),
    ("ibm", "IBM"),
    ("ibb", "İBB"),
    ("iett", "İETT"),
    ("json", "JSON"),
    ("kdv", "KDV"),
    ("kpss", "KPSS"),
    ("kvkk", "KVKK"),
    ("kyk", "KYK"),
    ("meb", "MEB"),
    ("mhp", "MHP"),
    ("mit", "MİT"),
    ("mtv", "MTV"),
    ("nasa", "NASA"),
    ("nato", "NATO"),
    ("nba", "NBA"),
    ("osym", "ÖSYM"),
    ("ösym", "ÖSYM"),
    ("otv", "ÖTV"),
    ("ötv", "ÖTV"),
    ("pdf", "PDF"),
    ("ptt", "PTT"),
    ("ram", "RAM"),
    ("rtuk", "RTÜK"),
    ("rtük", "RTÜK"),
    ("sgk", "SGK"),
    ("sms", "SMS"),
    ("sql", "SQL"),
    ("ssd", "SSD"),
    ("tbmm", "TBMM"),
    ("tckn", "TCKN"),
    ("tcmb", "TCMB"),
    ("tdk", "TDK"),
    ("tff", "TFF"),
    ("thy", "THY"),
    ("trt", "TRT"),
    ("ts", "TS"),
    ("tsk", "TSK"),
    ("tubitak", "TÜBİTAK"),
    ("tübitak", "TÜBİTAK"),
    ("tuik", "TÜİK"),
    ("tüik", "TÜİK"),
    ("uefa", "UEFA"),
    ("unesco", "UNESCO"),
    ("unicef", "UNICEF"),
    ("url", "URL"),
    ("usb", "USB"),
    ("usd", "USD"),
    ("vkn", "VKN"),
    ("who", "WHO"),
    ("yks", "YKS"),
    ("yök", "YÖK"),
];

/// TDK canonical separate-written Turkish expressions for `S6` splits.
/// Every entry is verified at build time against `Analyzer::Strict` to guarantee valid
/// single words are NEVER split and every target word is `Strict` valid.
const SEED_TDK_SPLITS: &[(&str, &str)] = &[
    ("tabiki", "tabii ki"),
    ("tabiiki", "tabii ki"),
    ("tabikide", "tabii ki de"),
    ("herşey", "her şey"),
    ("hersey", "her şey"),
    ("herşeyi", "her şeyi"),
    ("herseyi", "her şeyi"),
    ("herşeyin", "her şeyin"),
    ("herseyin", "her şeyin"),
    ("herşeyden", "her şeyden"),
    ("herseyden", "her şeyden"),
    ("herşeye", "her şeye"),
    ("herseye", "her şeye"),
    ("herşeyde", "her şeyde"),
    ("herseyde", "her şeyde"),
    ("herşeyle", "her şeyle"),
    ("herseyle", "her şeyle"),
    ("birşey", "bir şey"),
    ("birsey", "bir şey"),
    ("bişey", "bir şey"),
    ("bisey", "bir şey"),
    ("birşeyi", "bir şeyi"),
    ("bişeyi", "bir şeyi"),
    ("birşeyler", "bir şeyler"),
    ("bişeyler", "bir şeyler"),
    ("biseyler", "bir şeyler"),
    ("birşeyin", "bir şeyin"),
    ("birşeyden", "bir şeyden"),
    ("birşeye", "bir şeye"),
    ("hiçbirşey", "hiçbir şey"),
    ("hicbirsey", "hiçbir şey"),
    ("hiçbişey", "hiçbir şey"),
    ("hicbisey", "hiçbir şey"),
    ("herhangibir", "herhangi bir"),
    ("herzaman", "her zaman"),
    ("hergün", "her gün"),
    ("hergun", "her gün"),
    ("heryer", "her yer"),
    ("heryerde", "her yerde"),
    ("heryere", "her yere"),
    ("heryerden", "her yerden"),
    ("herbiri", "her biri"),
    ("hertürlü", "her türlü"),
    ("herturlu", "her türlü"),
    ("herşekilde", "her şekilde"),
    ("sağol", "sağ ol"),
    ("sagol", "sağ ol"),
    ("saol", "sağ ol"),
    ("sağolun", "sağ olun"),
    ("sagolun", "sağ olun"),
    ("saolun", "sağ olun"),
    ("sağolasın", "sağ olasın"),
    ("sagolasin", "sağ olasın"),
    ("sağolsun", "sağ olsun"),
    ("sagolsun", "sağ olsun"),
    ("hoşgeldin", "hoş geldin"),
    ("hosgeldin", "hoş geldin"),
    ("hoşgeldiniz", "hoş geldiniz"),
    ("hosgeldiniz", "hoş geldiniz"),
    ("hoşçakal", "hoşça kal"),
    ("hoscakal", "hoşça kal"),
    ("hoşçakalın", "hoşça kalın"),
    ("hoscakalin", "hoşça kalın"),
    ("hoşbulduk", "hoş bulduk"),
    ("hosbulduk", "hoş bulduk"),
    ("peşpeşe", "peş peşe"),
    ("pespese", "peş peşe"),
    ("ardarda", "art arda"),
    ("yanyana", "yan yana"),
    ("elele", "el ele"),
    ("yüzyüze", "yüz yüze"),
    ("yuzyuze", "yüz yüze"),
    ("gözgöze", "göz göze"),
    ("gozgoze", "göz göze"),
    ("başbaşa", "baş başa"),
    ("basbasa", "baş başa"),
    ("kolkola", "kol kola"),
    ("sırtsırta", "sırt sırta"),
    ("birarada", "bir arada"),
    ("biraraya", "bir araya"),
    ("haftasonu", "hafta sonu"),
    ("haftasonları", "hafta sonları"),
    ("haftaiçi", "hafta içi"),
    ("haftaici", "hafta içi"),
    ("yurtiçi", "yurt içi"),
    ("yurtici", "yurt içi"),
    ("yurtdışı", "yurt dışı"),
    ("yurtdisi", "yurt dışı"),
    ("yada", "ya da"),
    ("iyiki", "iyi ki"),
    ("demekki", "demek ki"),
    ("öyleki", "öyle ki"),
    ("oyleki", "öyle ki"),
    ("böyleki", "böyle ki"),
    ("şuan", "şu an"),
    ("suan", "şu an"),
    ("şuanda", "şu anda"),
    ("suanda", "şu anda"),
    ("buarada", "bu arada"),
    ("busefer", "bu sefer"),
    ("bukadar", "bu kadar"),
    ("okadar", "o kadar"),
    ("nekadar", "ne kadar"),
    ("nezaman", "ne zaman"),
    ("hemde", "hem de"),
    ("yinede", "yine de"),
    ("genede", "gene de"),
    ("pekçok", "pek çok"),
    ("pekcok", "pek çok"),
    ("birtek", "bir tek"),
    ("birsürü", "bir sürü"),
    ("birsuru", "bir sürü"),
    ("biranda", "bir anda"),
    ("birgün", "bir gün"),
    ("birgun", "bir gün"),
    ("birkez", "bir kez"),
    ("birdaha", "bir daha"),
    ("birkere", "bir kere"),
    ("ikidebir", "ikide bir"),
    ("hiçkimse", "hiç kimse"),
    ("hickimse", "hiç kimse"),
    ("hiçbirzaman", "hiçbir zaman"),
    ("farketmek", "fark etmek"),
    ("farkettim", "fark ettim"),
    ("farketti", "fark etti"),
    ("farkettik", "fark ettik"),
    ("farketmez", "fark etmez"),
    ("farketmedim", "fark etmedim"),
    ("farketmeden", "fark etmeden"),
    ("terketmek", "terk etmek"),
    ("terketti", "terk etti"),
    ("arzetmek", "arz etmek"),
    ("haketmek", "hak etmek"),
    ("haketti", "hak etti"),
    ("hakettim", "hak ettim"),
    ("haketmiyor", "hak etmiyor"),
    ("sözetmek", "söz etmek"),
    ("sozetmek", "söz etmek"),
    ("yoketmek", "yok etmek"),
    ("varolmak", "var olmak"),
    ("artarda", "art arda"),
    ("geliyormusun", "geliyor musun"),
    ("biliyormusun", "biliyor musun"),
    ("varmı", "var mı"),
    ("yokmu", "yok mu"),
    ("değilmi", "değil mi"),
    ("degilmi", "değil mi"),
    ("olurmu", "olur mu"),
    ("olmazmı", "olmaz mı"),
    ("nasılsın", "nasılsın"), // skipped automatically because target == source
];

/// High-confidence TDK canonical compounds for `S6` merges.
const SEED_TDK_MERGES: &[(&str, &str, &str)] = &[
    ("yardım", "sever", "yardımsever"),
    ("vatan", "sever", "vatansever"),
    ("hayvan", "sever", "hayvansever"),
    ("kitap", "sever", "kitapsever"),
    ("sanat", "sever", "sanatsever"),
    ("doğa", "sever", "doğasever"),
    ("barış", "sever", "barışsever"),
    ("konuk", "sever", "konuksever"),
    ("misafir", "perver", "misafirperver"),
    ("her", "hangi", "herhangi"),
    ("hiç", "bir", "hiçbir"),
    ("bir", "çok", "birçok"),
    ("bir", "kaç", "birkaç"),
    ("bir", "az", "biraz"),
    ("bir", "takım", "birtakım"),
    ("bilgi", "sayar", "bilgisayar"),
    ("gök", "yüzü", "gökyüzü"),
    ("yer", "yüzü", "yeryüzü"),
    ("baş", "bakan", "başbakan"),
    ("baş", "kent", "başkent"),
    ("millet", "vekili", "milletvekili"),
    ("cumhur", "başkanı", "cumhurbaşkanı"),
    ("büyük", "şehir", "büyükşehir"),
    ("buz", "dolabı", "buzdolabı"),
    ("ak", "ciğer", "akciğer"),
    ("kara", "ciğer", "karaciğer"),
    ("alt", "yapı", "altyapı"),
    ("üst", "yapı", "üstyapı"),
    ("ön", "görü", "öngörü"),
    ("ana", "yasa", "anayasa"),
    ("ana", "okulu", "anaokulu"),
    ("ilk", "okul", "ilkokul"),
    ("orta", "okul", "ortaokul"),
    ("yüksek", "okul", "yüksekokul"),
    ("hava", "limanı", "havalimanı"),
    ("hava", "alanı", "havaalanı"),
    ("dere", "otu", "dereotu"),
    ("zeytin", "yağı", "zeytinyağı"),
    ("ay", "çiçeği", "ayçiçeği"),
];

// ============================================================================
// Section 1: Anti-Leakage Guards, Turkish Helpers & Deterministic RNG
// ============================================================================

/// Turkish-aware lowercase folding that maps `'I' -> 'ı'` and `'İ' / 'I\u{0307}' -> 'i'`.
fn tr_lower_fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            'I' => {
                if chars.peek() == Some(&'\u{0307}') {
                    let _ = chars.next();
                    out.push('i');
                } else {
                    out.push('ı');
                }
            }
            'İ' => out.push('i'),
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

/// Computes streaming SHA-256 hex digest of a file in O(1) RAM.
fn file_sha256_hex(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("read error {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_sha256(&hasher.finalize()))
}

/// Hard SHA-256 rejection guard against `#Turki$hTweets` `data.txt`.
pub fn reject_forbidden_sha256_hex(hex: &str, label: &str) -> Result<(), String> {
    if hex.eq_ignore_ascii_case(FORBIDDEN_TWEETS_SHA256) {
        return Err(format!(
            "SIZINTI KALKANI: {label} matches forbidden #Turki$hTweets SHA-256 ({FORBIDDEN_TWEETS_SHA256})"
        ));
    }
    Ok(())
}

fn check_path_string_leakage(raw: &str) -> Result<(), String> {
    let folded = tr_lower_fold(raw).replace('ı', "i");
    for pat in ["turkishtweets", "imst", "handtagged"] {
        if folded.contains(pat) {
            return Err(format!(
                "SIZINTI KALKANI: forbidden evaluation corpus marker '{pat}' in path '{raw}'"
            ));
        }
    }
    Ok(())
}

/// Hard anti-leakage guard rejecting forbidden paths (`turkishtweets`, `imst`, `handtagged`
/// under Turkish case folding) and rejecting any existing file whose SHA-256 matches
/// `#Turki$hTweets` `data.txt`.
pub fn reject_forbidden_corpus_path(path: &Path) -> Result<(), String> {
    check_path_string_leakage(&path.to_string_lossy())?;
    if let Ok(canon) = fs::canonicalize(path) {
        check_path_string_leakage(&canon.to_string_lossy())?;
        if canon.is_file() {
            let hex = file_sha256_hex(&canon)?;
            reject_forbidden_sha256_hex(&hex, &canon.to_string_lossy())?;
        }
    }
    Ok(())
}

fn find_repo_root() -> Option<PathBuf> {
    let mut cur = env::current_dir().ok()?;
    loop {
        if cur.join(".git").exists() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn reject_path_inside_repo(path: &Path) -> Result<(), String> {
    let Some(repo) = find_repo_root() else {
        return Ok(());
    };
    let repo_canon = fs::canonicalize(&repo).unwrap_or(repo);
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map_err(|e| format!("current_dir failed: {e}"))?
            .join(path)
    };
    let resolved = fs::canonicalize(&abs).unwrap_or(abs);
    if resolved == repo_canon || resolved.starts_with(&repo_canon) {
        return Err(format!(
            "DEPO KALKANI: intermediate/corpus directory must be outside git repo: {} (repo: {})",
            resolved.display(),
            repo_canon.display()
        ));
    }
    Ok(())
}

/// Deterministic SplitMix64 PRNG.
#[derive(Clone)]
struct Rng64(u64);

impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut z = self.0;
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    fn range(&mut self, bound: usize) -> usize {
        if bound == 0 {
            0
        } else {
            (self.next_u64() as usize) % bound
        }
    }

    #[inline]
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.range(i + 1);
            slice.swap(i, j);
        }
    }
}

#[inline]
fn tr_upper_char(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        'ç' => 'Ç',
        'ğ' => 'Ğ',
        'ö' => 'Ö',
        'ş' => 'Ş',
        'ü' => 'Ü',
        'â' => 'Â',
        'î' => 'Î',
        'û' => 'Û',
        other => other.to_ascii_uppercase(),
    }
}

#[inline]
fn is_all_lowercase(s: &str) -> bool {
    let mut saw_alpha = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            saw_alpha = true;
            if c.is_uppercase() {
                return false;
            }
        }
    }
    saw_alpha
}

#[inline]
fn is_all_uppercase(s: &str) -> bool {
    let mut saw_alpha = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            saw_alpha = true;
            if c.is_lowercase() {
                return false;
            }
        }
    }
    saw_alpha
}

#[inline]
fn is_title_case(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_uppercase() {
        return false;
    }
    let mut saw_lower = false;
    for c in chars {
        if c.is_alphabetic() {
            if c.is_uppercase() {
                return false;
            }
            saw_lower = true;
        }
    }
    saw_lower
}

#[inline]
fn is_mixed_case(s: &str) -> bool {
    let mut has_upper = false;
    let mut has_lower = false;
    let mut upper_after_first = false;
    for (idx, c) in s.chars().enumerate() {
        if c.is_uppercase() {
            has_upper = true;
            if idx > 0 {
                upper_after_first = true;
            }
        } else if c.is_lowercase() {
            has_lower = true;
        }
    }
    has_upper && has_lower && upper_after_first
}

#[inline]
fn has_turkish_diacritic(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            'ç' | 'Ç'
                | 'ğ'
                | 'Ğ'
                | 'ı'
                | 'İ'
                | 'ö'
                | 'Ö'
                | 'ş'
                | 'Ş'
                | 'ü'
                | 'Ü'
                | 'â'
                | 'Â'
                | 'î'
                | 'Î'
                | 'û'
                | 'Û'
        )
    })
}

fn fold_diacritics_keep_case(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ç' => 'c',
            'Ç' => 'C',
            'ğ' => 'g',
            'Ğ' => 'G',
            'ı' | 'î' => 'i',
            'İ' | 'Î' => 'I',
            'ö' => 'o',
            'Ö' => 'O',
            'ş' => 's',
            'Ş' => 'S',
            'ü' | 'û' => 'u',
            'Ü' | 'Û' => 'U',
            'â' => 'a',
            'Â' => 'A',
            other => other,
        })
        .collect()
}

#[inline]
fn is_ascii_ambiguous_char(c: char) -> bool {
    matches!(
        c,
        'c' | 'g' | 'i' | 'o' | 's' | 'u' | 'C' | 'G' | 'I' | 'O' | 'S' | 'U'
    )
}

#[inline]
fn split_apostrophe(s: &str) -> Option<(&str, &str)> {
    let idx = s.find(['\'', '’'])?;
    if idx == 0 {
        return None;
    }
    let ch_len = s[idx..].chars().next()?.len_utf8();
    let stem = &s[..idx];
    let tail = &s[idx + ch_len..];
    if tail.is_empty() {
        None
    } else {
        Some((stem, tail))
    }
}

/// Computes Kneser-Ney bigram lift `ln P_KN(curr | prev) - ln P_uni(curr)` clamped to `[-6.0, 6.0]`.
pub fn compute_kn_bigram_lift(
    c_prev_curr: u64,
    c_prev: u64,
    cont_curr: u64,
    total_unique_bigrams: u64,
    prev_unique_followers: u64,
    uni_prob_curr: f64,
    discount: f64,
) -> f32 {
    if c_prev == 0 || total_unique_bigrams == 0 || uni_prob_curr <= 0.0 {
        return DEFAULT_BI_MISSING_PENALTY;
    }
    let c_p = c_prev as f64;
    let c_pc = c_prev_curr as f64;
    let d = discount.clamp(0.1, 0.95);
    let first = (c_pc - d).max(0.0) / c_p;
    let lambda = (d * (prev_unique_followers as f64) / c_p).clamp(0.0, 1.0);
    let p_cont = ((cont_curr.max(1) as f64) / (total_unique_bigrams as f64)).max(1e-12);
    let p_kn = (first + lambda * p_cont).max(1e-12);
    let lift = p_kn.ln() - uni_prob_curr.max(1e-12).ln();
    if !lift.is_finite() {
        return DEFAULT_BI_MISSING_PENALTY;
    }
    (lift as f32).clamp(-6.0, 6.0)
}

/// Packs observed lowercase/TitleCase/ALL-CAPS counts and role flags into a 16-bit [`CasingRole`].
pub fn pack_casing_role(lower_cnt: u64, title_cnt: u64, upper_cnt: u64, flags: u16) -> CasingRole {
    let total = lower_cnt
        .saturating_add(title_cnt)
        .saturating_add(upper_cnt);
    if total == 0 {
        return CasingRole::new(0, 0, 0, flags);
    }
    let to_bucket = |c: u64| -> u8 {
        if c == 0 {
            0
        } else {
            let ratio = (c as f64) / (total as f64);
            ((ratio * 15.0).round() as u8).clamp(1, 15)
        }
    };
    CasingRole::new(
        to_bucket(lower_cnt),
        to_bucket(title_cnt),
        to_bucket(upper_cnt),
        flags,
    )
}

// ============================================================================
// Section 2: 7-Channel Deterministic Synthetic Noise Generator
// ============================================================================

/// Atomic synthetic noise channels generated from clean Turkish sentences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoiseChannel {
    Deascii,
    SpokenVerb,
    Elongation,
    VowelDrop,
    Typo,
    CliticSplitMerge,
    ProperCasingApostrophe,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntheticExample {
    pub noisy: String,
    pub gold: String,
    pub ops: Vec<NoiseChannel>,
}

/// Aligned span-level synthetic training example for Semi-Markov `S7` training.
#[derive(Clone, Debug)]
struct AlignedSpan {
    src_start: usize,
    src_end: usize,
    gold_target: String,
}

#[derive(Clone, Debug)]
struct AlignedSyntheticExample {
    noisy_tokens: Vec<String>,
    spans: Vec<AlignedSpan>,
    ops: Vec<NoiseChannel>,
}

const SPOKEN_VERB_PATTERNS: &[(&str, &str)] = &[
    ("iyorum", "iyom"),
    ("ıyorum", "ıyom"),
    ("uyorum", "uyom"),
    ("üyorum", "üyom"),
    ("iyorsun", "iyon"),
    ("ıyorsun", "ıyon"),
    ("uyorsun", "uyon"),
    ("üyorsun", "üyon"),
    ("iyoruz", "iyoz"),
    ("ıyoruz", "ıyoz"),
    ("uyoruz", "uyoz"),
    ("üyoruz", "üyoz"),
    ("iyorlar", "iyolar"),
    ("ıyorlar", "ıyolar"),
    ("uyorlar", "uyolar"),
    ("üyorlar", "üyolar"),
    ("iyordum", "iyodum"),
    ("ıyordum", "ıyodum"),
    ("uyordum", "uyodum"),
    ("üyordum", "üyodum"),
    ("iyormuş", "iyomuş"),
    ("ıyormuş", "ıyomuş"),
    ("uyormuş", "uyomuş"),
    ("üyormuş", "üyomuş"),
    ("iyor", "iyo"),
    ("ıyor", "ıyo"),
    ("uyor", "uyo"),
    ("üyor", "üyo"),
    ("eceğim", "icem"),
    ("acağım", "ıcam"),
    ("eceğiz", "icez"),
    ("acağız", "ıcaz"),
    ("eceksin", "icen"),
    ("acaksın", "ıcan"),
    ("ecek", "icek"),
    ("acak", "ıcak"),
];

const SPOKEN_SHORTHAND_MAP: &[(&str, &str)] = &[
    ("değil", "deil"),
    ("çünkü", "çünki"),
    ("herhalde", "heralde"),
    ("maalesef", "malesef"),
    ("tamam", "tmm"),
    ("selam", "slm"),
    ("merhaba", "mrb"),
    ("galiba", "galba"),
    ("vallahi", "valla"),
    ("hakikaten", "hakkaten"),
    ("herkes", "herkez"),
    ("yalnız", "yanlız"),
    ("yanlış", "yalnış"),
    ("sürpriz", "süpriz"),
    ("birkaç", "bikaç"),
    ("bir", "bi"),
];

const SYNTH_FUSE_PAIRS: &[(&str, &str, &str)] = &[
    ("tabii", "ki", "tabiki"),
    ("her", "şey", "herşey"),
    ("bir", "şey", "birşey"),
    ("hiçbir", "şey", "hiçbirşey"),
    ("sağ", "ol", "sağol"),
    ("sağ", "olun", "sağolun"),
    ("hoş", "geldin", "hoşgeldin"),
    ("hoş", "geldiniz", "hoşgeldiniz"),
    ("hoşça", "kal", "hoşçakal"),
    ("ya", "da", "yada"),
    ("iyi", "ki", "iyiki"),
    ("demek", "ki", "demekki"),
    ("her", "zaman", "herzaman"),
    ("her", "gün", "hergün"),
    ("hafta", "sonu", "haftasonu"),
    ("şu", "an", "şuan"),
    ("bu", "arada", "buarada"),
    ("yan", "yana", "yanyana"),
    ("art", "arda", "ardarda"),
    ("peş", "peşe", "peşpeşe"),
    ("bir", "arada", "birarada"),
    ("var", "mı", "varmı"),
    ("yok", "mu", "yokmu"),
    ("değil", "mi", "değilmi"),
    ("olacak", "mı", "olacakmı"),
    ("geliyor", "musun", "geliyormusun"),
    ("biliyor", "musun", "biliyormusun"),
];

const SYNTH_SPLIT_COMPOUNDS: &[(&str, &str, &str)] = &[
    ("yardımsever", "yardım", "sever"),
    ("vatansever", "vatan", "sever"),
    ("hayvansever", "hayvan", "sever"),
    ("kitapsever", "kitap", "sever"),
    ("sanatsever", "sanat", "sever"),
    ("birçok", "bir", "çok"),
    ("birkaç", "bir", "kaç"),
    ("hiçbir", "hiç", "bir"),
    ("herhangi", "her", "hangi"),
    ("biraz", "bir", "az"),
    ("bilgisayar", "bilgi", "sayar"),
    ("gökyüzü", "gök", "yüzü"),
    ("yeryüzü", "yer", "yüzü"),
    ("başbakan", "baş", "bakan"),
    ("büyükşehir", "büyük", "şehir"),
    ("milletvekili", "millet", "vekili"),
    ("cumhurbaşkanı", "cumhur", "başkanı"),
];

fn apply_spoken_verb_noise(word: &str) -> Option<String> {
    if !is_all_lowercase(word) {
        return None;
    }
    for &(gold, spoken) in SPOKEN_SHORTHAND_MAP {
        if word == gold {
            return Some(spoken.to_owned());
        }
    }
    for &(sfx, rep) in SPOKEN_VERB_PATTERNS {
        if word.len() > sfx.len() + 2
            && let Some(stem) = word.strip_suffix(sfx)
        {
            return Some(format!("{stem}{rep}"));
        }
    }
    None
}

fn apply_elongation_noise(word: &str, rng: &mut Rng64) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 3 || !is_all_lowercase(word) {
        return None;
    }
    let eligible: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| {
            matches!(
                c,
                'a' | 'e' | 'ı' | 'i' | 'o' | 'ö' | 'u' | 'ü' | 'r' | 'l' | 'm' | 'n' | 's' | 'ş'
            )
            .then_some(i)
        })
        .collect();
    if eligible.is_empty() {
        return None;
    }
    let pos = eligible[rng.range(eligible.len())];
    let repeat = 3 + rng.range(3); // 3..=5 total copies
    let mut out = String::with_capacity(word.len() + 8);
    for (i, &c) in chars.iter().enumerate() {
        if i == pos {
            for _ in 0..repeat {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

fn apply_vowel_drop_noise(word: &str, rng: &mut Rng64) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 5 || !chars.iter().all(|c| c.is_alphabetic()) || !is_all_lowercase(word) {
        return None;
    }
    let vowel_positions: Vec<usize> = chars
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(i, &c)| {
            matches!(c, 'a' | 'e' | 'ı' | 'i' | 'o' | 'ö' | 'u' | 'ü').then_some(i)
        })
        .collect();
    if vowel_positions.is_empty() {
        return None;
    }
    let drop_count = if vowel_positions.len() >= 2 && rng.range(2) == 0 {
        2
    } else {
        1
    };
    let mut dropped = BTreeSet::new();
    for _ in 0..drop_count {
        let idx = vowel_positions[rng.range(vowel_positions.len())];
        dropped.insert(idx);
    }
    let mut out = String::with_capacity(word.len());
    for (i, &c) in chars.iter().enumerate() {
        if !dropped.contains(&i) {
            out.push(c);
        }
    }
    if out.chars().count() >= 3 && out != word {
        Some(out)
    } else {
        None
    }
}

fn normalize_curly_apostrophes(s: &str) -> Cow<'_, str> {
    if !s.contains(['’', '‘', '‛', 'ʼ']) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(
        s.chars()
            .map(|c| match c {
                '’' | '‘' | '‛' | 'ʼ' => '\'',
                other => other,
            })
            .collect(),
    )
}

#[inline]
fn lm_lower_token(tok: &str) -> String {
    if tok.is_ascii() && is_mixed_case(tok) {
        tok.to_ascii_lowercase()
    } else {
        kucult(tok)
    }
}

/// Drops a strict proper subset (`1 .. positions.len()`) of Turkish diacritics inside a word
/// containing `>= 2` explicit Turkish diacritics (`çalışıyorum` -> `çalisiyorum`, `görüşmek` ->
/// `görüsmek`), leaving at least one explicit diacritic intact.
fn fold_partial_diacritics_word(word: &str, rng: &mut Rng64) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    let diac_pos: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| {
            matches!(
                c,
                'ç' | 'ğ' | 'ı' | 'ö' | 'ş' | 'ü' | 'Ç' | 'Ğ' | 'İ' | 'Ö' | 'Ş' | 'Ü'
            )
            .then_some(i)
        })
        .collect();
    if diac_pos.len() < 2 {
        return None;
    }
    let drop_n = 1 + rng.range(diac_pos.len() - 1);
    let mut order = diac_pos;
    rng.shuffle(&mut order);
    let drop_set: BTreeSet<usize> = order.into_iter().take(drop_n).collect();
    let mut out = String::with_capacity(word.len());
    for (i, &c) in chars.iter().enumerate() {
        if drop_set.contains(&i) {
            let folded = match c {
                'ç' => 'c',
                'ğ' => 'g',
                'ı' => 'i',
                'ö' => 'o',
                'ş' => 's',
                'ü' => 'u',
                'Ç' => 'C',
                'Ğ' => 'G',
                'İ' => 'I',
                'Ö' => 'O',
                'Ş' => 'S',
                'Ü' => 'U',
                other => other,
            };
            out.push(folded);
        } else {
            out.push(c);
        }
    }
    if out != word { Some(out) } else { None }
}

fn apply_simple_typo_noise(word: &str, rng: &mut Rng64) -> Option<String> {
    let mut chars: Vec<char> = word.chars().collect();
    if chars.len() < 4 || !chars.iter().all(|c| c.is_alphabetic()) {
        return None;
    }
    let q_pairs: &[(char, &[char])] = &[
        ('a', &['s', 'q', 'z', 'w']),
        ('s', &['a', 'd', 'w', 'x']),
        ('d', &['s', 'f', 'e', 'x']),
        ('f', &['d', 'g', 'r', 'c']),
        ('g', &['f', 'h', 't', 'v']),
        ('h', &['g', 'j', 'y', 'b']),
        ('j', &['h', 'k', 'u', 'n']),
        ('k', &['j', 'l', 'ı', 'm']),
        ('l', &['k', 'ş', 'o', 'ö']),
        ('ş', &['l', 'i', 'p', 'ğ', 'ç']),
        ('i', &['ş', 'ğ', 'ü']),
        ('e', &['w', 'r', 'd', 's']),
        ('r', &['e', 't', 'f', 'd']),
        ('t', &['r', 'y', 'g', 'f']),
        ('y', &['t', 'u', 'h', 'g']),
        ('u', &['y', 'ı', 'j', 'h']),
        ('ı', &['u', 'o', 'k', 'j']),
        ('o', &['ı', 'p', 'l', 'k']),
        ('p', &['o', 'ğ', 'ş', 'l']),
        ('ğ', &['p', 'ü', 'ş', 'i']),
        ('ü', &['ğ', 'i']),
        ('z', &['a', 's', 'x']),
        ('c', &['x', 'v', 'd', 'f']),
        ('v', &['c', 'b', 'f', 'g']),
        ('b', &['v', 'n', 'g', 'h']),
        ('n', &['b', 'm', 'h', 'j']),
        ('m', &['n', 'ö', 'j', 'k']),
        ('ö', &['m', 'ç', 'k', 'l']),
        ('ç', &['ö', 'l', 'ş']),
    ];
    let voicing_pairs: &[(char, &[char])] = &[
        ('p', &['b']),
        ('b', &['p']),
        ('t', &['d']),
        ('d', &['t']),
        ('k', &['g', 'ğ']),
        ('g', &['k']),
        ('ğ', &['k']),
        ('c', &['ç']),
        ('ç', &['c']),
    ];

    let kind = rng.range(5);
    match kind {
        0 => {
            // Adjacent transposition.
            let cands: Vec<usize> = (0..chars.len() - 1)
                .filter(|&i| chars[i] != chars[i + 1])
                .collect();
            if cands.is_empty() {
                return None;
            }
            let pos = cands[rng.range(cands.len())];
            chars.swap(pos, pos + 1);
        }
        1 => {
            // Single interior deletion.
            let pos = 1 + rng.range(chars.len() - 1);
            chars.remove(pos);
        }
        2 => {
            // Turkish Q-keyboard nearby substitution (including Turkish diacritic keys).
            let mut cands = Vec::new();
            for (i, &c) in chars.iter().enumerate() {
                if let Some(&(_, reps)) = q_pairs.iter().find(|&&(k, _)| k == c) {
                    cands.push((i, reps));
                }
            }
            if cands.is_empty() {
                return None;
            }
            let (pos, reps) = cands[rng.range(cands.len())];
            chars[pos] = reps[rng.range(reps.len())];
        }
        3 => {
            // Turkish voicing alternation swap (p<->b, t<->d, k<->g/ğ, c<->ç).
            let mut cands = Vec::new();
            for (i, &c) in chars.iter().enumerate() {
                if let Some(&(_, reps)) = voicing_pairs.iter().find(|&&(k, _)| k == c) {
                    cands.push((i, reps));
                }
            }
            if cands.is_empty() {
                return None;
            }
            let (pos, reps) = cands[rng.range(cands.len())];
            chars[pos] = reps[rng.range(reps.len())];
        }
        _ => {
            // Single interior insertion (duplicate or adjacent Q-neighbor key).
            let pos = 1 + rng.range(chars.len() - 1);
            let anchor = chars[pos];
            let ins = if let Some(&(_, reps)) = q_pairs.iter().find(|&&(k, _)| k == anchor)
                && rng.range(2) == 0
            {
                reps[rng.range(reps.len())]
            } else {
                anchor
            };
            chars.insert(pos, ins);
        }
    }
    let out: String = chars.into_iter().collect();
    if out != word { Some(out) } else { None }
}

fn is_question_clitic_token(lower: &str) -> bool {
    matches!(
        lower,
        "mı" | "mi"
            | "mu"
            | "mü"
            | "mısın"
            | "misin"
            | "musun"
            | "müsün"
            | "mıyım"
            | "miyim"
            | "muyum"
            | "müyüm"
            | "mısınız"
            | "misiniz"
            | "musunuz"
            | "müsünüz"
    )
}

/// Generates a deterministic 7-channel synthetic noisy example from a clean Turkish sentence.
///
/// - Preserves ~30% of sentences completely clean untouched (`ops.is_empty()`, `noisy == gold`).
/// - Preserves all protected spans (URLs, `@mentions`, `#hashtags`, emoticons, numbers, punct).
/// - Covers all 7 [`NoiseChannel`] categories cleanly and deterministically for any fixed `seed`.
pub fn generate_synthetic_example(clean_sentence: &str, seed: u64) -> SyntheticExample {
    let aligned = generate_aligned_synthetic_example(clean_sentence, seed, None);
    let noisy = aligned.noisy_tokens.join(" ");
    let gold = aligned
        .spans
        .iter()
        .map(|s| s.gold_target.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    SyntheticExample {
        noisy,
        gold,
        ops: aligned.ops,
    }
}

fn generate_aligned_synthetic_example(
    clean_sentence: &str,
    seed: u64,
    analyzer: Option<&Analyzer>,
) -> AlignedSyntheticExample {
    let mut rng = Rng64::new(seed);
    let normalized_clean = normalize_curly_apostrophes(clean_sentence);
    let clean_ref: &str = normalized_clean.as_ref();
    let scanned = scan_protected_tokens(clean_ref);
    if scanned.is_empty() {
        return AlignedSyntheticExample {
            noisy_tokens: Vec::new(),
            spans: Vec::new(),
            ops: Vec::new(),
        };
    }

    let make_clean = || {
        let noisy_tokens: Vec<String> = scanned.iter().map(|t| t.text.to_owned()).collect();
        let spans: Vec<AlignedSpan> = scanned
            .iter()
            .enumerate()
            .map(|(i, t)| AlignedSpan {
                src_start: i,
                src_end: i + 1,
                gold_target: t.text.to_owned(),
            })
            .collect();
        AlignedSyntheticExample {
            noisy_tokens,
            spans,
            ops: Vec::new(),
        }
    };

    // ~28% completely untouched clean sentences to enforce Clean-IV & formal preservation!
    if rng.next_f64() < 0.28 {
        return make_clean();
    }

    // Choose a mix of active channels for this sentence (Spec §5.4 complete 7 channels, including
    // 100% / 50% / 25% mixed diacritic drop tiers and intra-word partial diacritic drops).
    let diac_roll = rng.next_f64();
    let diac_prob = if diac_roll < 0.32 {
        1.0 // 100% ASCII fold
    } else if diac_roll < 0.56 {
        0.50 // 50% mixed fold
    } else if diac_roll < 0.78 {
        0.25 // 25% light mixed fold (Spec §5.4)
    } else {
        0.0
    };
    let do_partial_diac = diac_prob < 1.0 && rng.next_f64() < 0.45;
    let do_lower_bos_common = rng.next_f64() < 0.35;
    let do_proper = rng.next_f64() < 0.70;
    let do_clitic = rng.next_f64() < 0.68;
    let do_spoken = rng.next_f64() < 0.50;
    let do_elong = rng.next_f64() < 0.30;
    let do_vowel_drop = rng.next_f64() < 0.38;
    let do_typo = rng.next_f64() < 0.38;

    let mut noisy_tokens: Vec<String> = Vec::with_capacity(scanned.len() + 2);
    let mut spans: Vec<AlignedSpan> = Vec::with_capacity(scanned.len() + 2);
    let mut ops_set: BTreeSet<NoiseChannel> = BTreeSet::new();

    let mut i = 0usize;
    let mut word_pos = 0usize;
    let mut elong_used = false;
    let mut vdrop_used = false;
    let mut typo_used = false;
    let mut oov_fuse_used = false;

    while i < scanned.len() {
        let tok = scanned[i];
        if tok.class == TokenClass::Protected {
            let idx = noisy_tokens.len();
            noisy_tokens.push(tok.text.to_owned());
            spans.push(AlignedSpan {
                src_start: idx,
                src_end: idx + 1,
                gold_target: tok.text.to_owned(),
            });
            i += 1;
            continue;
        }

        // Channel 6A: Fuse 2 clean words into 1 noisy token (requires 1->2 Split recovery,
        // covering TDK split pairs, question/da/ki clitics, and generic OOV S0+S0 word pairs).
        if do_clitic
            && i + 1 < scanned.len()
            && scanned[i + 1].class == TokenClass::Word
            && clean_ref
                .get(tok.end..scanned[i + 1].start)
                .is_some_and(|g| !g.is_empty() && g.bytes().all(|b| b == b' ' || b == b'\t'))
        {
            let w0 = tok.text;
            let w1 = scanned[i + 1].text;
            let l0 = kucult(w0);
            let l1 = kucult(w1);

            let fused_hit: Option<String> = SYNTH_FUSE_PAIRS
                .iter()
                .find(|&&(a, b, _)| a == l0 && b == l1)
                .map(|&(_, _, fused)| fused.to_owned())
                .or_else(|| {
                    if is_question_clitic_token(&l1) && w0.chars().count() >= 2 {
                        Some(format!("{w0}{w1}"))
                    } else if (l1 == "da" || l1 == "de" || l1 == "ki")
                        && w0.chars().count() >= 3
                        && is_all_lowercase(w0)
                        && is_all_lowercase(w1)
                        && rng.next_f64() < 0.35
                    {
                        let candidate = format!("{w0}{w1}");
                        let is_strict = analyzer.is_some_and(|az| {
                            !az.analyze_with_mode(&candidate, AnalysisMode::Strict)
                                .is_empty()
                        });
                        if !is_strict { Some(candidate) } else { None }
                    } else if !oov_fuse_used
                        && w0.chars().count() >= 3
                        && w1.chars().count() >= 3
                        && (w0.chars().count() + w1.chars().count()) <= 16
                        && is_all_lowercase(w0)
                        && is_all_lowercase(w1)
                        && !w0.contains('\'')
                        && !w1.contains('\'')
                        && rng.next_f64() < 0.14
                    {
                        let candidate = format!("{w0}{w1}");
                        let is_morph = analyzer.is_some_and(|az| {
                            !az.analyze_with_mode(&candidate, AnalysisMode::Flexible)
                                .is_empty()
                        });
                        if !is_morph {
                            oov_fuse_used = true;
                            Some(candidate)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                });

            if let Some(mut fused) = fused_hit {
                let mut gold_pair = format!("{w0} {w1}");
                if word_pos == 0 && do_lower_bos_common && is_title_case(w0) {
                    let is_proper = analyzer.is_some_and(|az| {
                        let a = az.analyze_with_mode(w0, AnalysisMode::Strict);
                        !a.is_empty() && a.iter().all(|x| x.pos == Pos::ProperNoun)
                    });
                    if !is_proper {
                        gold_pair = format!("{l0} {w1}");
                    }
                }
                if diac_prob > 0.0 && (diac_prob >= 1.0 || rng.next_f64() < diac_prob) {
                    let folded = fold_diacritics_keep_case(&fused);
                    if folded != fused {
                        fused = folded;
                        ops_set.insert(NoiseChannel::Deascii);
                    }
                } else if do_partial_diac
                    && let Some(part) = fold_partial_diacritics_word(&fused, &mut rng)
                {
                    fused = part;
                    ops_set.insert(NoiseChannel::Deascii);
                }
                let src_idx = noisy_tokens.len();
                noisy_tokens.push(fused);
                spans.push(AlignedSpan {
                    src_start: src_idx,
                    src_end: src_idx + 1,
                    gold_target: gold_pair,
                });
                ops_set.insert(NoiseChannel::CliticSplitMerge);
                i += 2;
                word_pos += 2;
                continue;
            }
        }

        let mut gold_w = tok.text.to_owned();
        let lower_w = kucult(&gold_w);

        // Channel 6B: Split 1 clean compound into 2 noisy tokens (requires 2->1 Merge recovery).
        if do_clitic
            && let Some(&(_, left, right)) = SYNTH_SPLIT_COMPOUNDS
                .iter()
                .find(|&&(comp, _, _)| comp == lower_w)
        {
            let mut l_tok = if is_title_case(&gold_w) && word_pos == 0 && !do_lower_bos_common {
                let mut cs = left.chars();
                match cs.next() {
                    Some(first) => format!("{}{}", tr_upper_char(first), cs.as_str()),
                    None => left.to_owned(),
                }
            } else {
                if word_pos == 0 && do_lower_bos_common && is_title_case(&gold_w) {
                    gold_w = lower_w.clone();
                }
                left.to_owned()
            };
            let mut r_tok = right.to_owned();
            if diac_prob > 0.0 && (diac_prob >= 1.0 || rng.next_f64() < diac_prob) {
                let fl = fold_diacritics_keep_case(&l_tok);
                let fr = fold_diacritics_keep_case(&r_tok);
                if fl != l_tok || fr != r_tok {
                    l_tok = fl;
                    r_tok = fr;
                    ops_set.insert(NoiseChannel::Deascii);
                }
            } else if do_partial_diac {
                if let Some(pl) = fold_partial_diacritics_word(&l_tok, &mut rng) {
                    l_tok = pl;
                    ops_set.insert(NoiseChannel::Deascii);
                }
                if let Some(pr) = fold_partial_diacritics_word(&r_tok, &mut rng) {
                    r_tok = pr;
                    ops_set.insert(NoiseChannel::Deascii);
                }
            }
            let src_start = noisy_tokens.len();
            noisy_tokens.push(l_tok);
            noisy_tokens.push(r_tok);
            spans.push(AlignedSpan {
                src_start,
                src_end: src_start + 2,
                gold_target: gold_w,
            });
            ops_set.insert(NoiseChannel::CliticSplitMerge);
            i += 1;
            word_pos += 1;
            continue;
        }

        // Determine if this token is a proper noun / apostrophe-proper / brand.
        let has_apos_proper = split_apostrophe(&gold_w)
            .is_some_and(|(stem, _)| stem.chars().next().is_some_and(char::is_uppercase));
        let is_non_bos_title_proper = word_pos > 0 && is_title_case(&gold_w);
        let is_mixed_brand = is_mixed_case(&gold_w);
        let mut is_bos_bare_proper = false;

        // If sentence-initial common word is lowercased in social-media simulation, lowercase
        // BOTH noisy and gold (matching kokek-norm's sentence-initial lowercase invariance contract).
        // If sentence-initial word is a pure proper noun (e.g. `İstanbul`, `Ankara`), keep gold
        // capitalized and allow Channel 7 to lowercase the noisy surface!
        if word_pos == 0 && is_title_case(&gold_w) && !has_apos_proper {
            let treat_as_proper = analyzer.is_some_and(|az| {
                let a = az.analyze_with_mode(&gold_w, AnalysisMode::Strict);
                !a.is_empty()
                    && a.iter()
                        .all(|x| matches!(x.pos, Pos::ProperNoun | Pos::Abbreviation))
            });
            if treat_as_proper {
                is_bos_bare_proper = true;
            } else if do_lower_bos_common {
                gold_w = lower_w.clone();
            }
        }

        let mut noisy_w = gold_w.clone();
        let mut word_mutated = false;

        // If this token is an unprotected ASCII clean OOV word (foreign/loanword/proper/neologism
        // not analyzed under Strict Turkish and not a mixed-case brand), leave it untouched as an
        // identity-gold example so S7 calibrates its OOV identity boundary cleanly!
        let is_unprotected_clean_oov = !is_mixed_brand
            && !has_turkish_diacritic(&gold_w)
            && analyzer.is_some_and(|az| {
                az.analyze_with_mode(&gold_w, AnalysisMode::Strict)
                    .iter()
                    .all(|a| az.is_vulgar_analysis(a))
            });
        if is_unprotected_clean_oov {
            let idx = noisy_tokens.len();
            noisy_tokens.push(gold_w.clone());
            spans.push(AlignedSpan {
                src_start: idx,
                src_end: idx + 1,
                gold_target: gold_w,
            });
            i += 1;
            word_pos += 1;
            continue;
        }

        // Channel 7: Proper-noun lowercasing & apostrophe drop (including BOS bare proper nouns).
        if do_proper
            && (has_apos_proper || is_non_bos_title_proper || is_bos_bare_proper || is_mixed_brand)
        {
            if let Some((stem, tail)) = split_apostrophe(&gold_w) {
                let mode = rng.range(3);
                noisy_w = match mode {
                    0 => format!("{}{}", kucult(stem), kucult(tail)),
                    1 => format!("{stem}{tail}"),
                    _ => format!("{}'{}", kucult(stem), kucult(tail)),
                };
            } else if is_mixed_brand && gold_w.is_ascii() {
                noisy_w = gold_w.to_ascii_lowercase();
            } else {
                noisy_w = kucult(&gold_w);
            }
            if noisy_w != gold_w {
                ops_set.insert(NoiseChannel::ProperCasingApostrophe);
                word_mutated = true;
            }
        }

        // Channel 2: Spoken Turkish verb contraction / shorthand.
        if !word_mutated
            && do_spoken
            && let Some(spoken) = apply_spoken_verb_noise(&noisy_w)
        {
            noisy_w = spoken;
            ops_set.insert(NoiseChannel::SpokenVerb);
            word_mutated = true;
        }

        // Channel 3: Elongation.
        if !word_mutated
            && do_elong
            && !elong_used
            && rng.next_f64() < 0.25
            && let Some(elong) = apply_elongation_noise(&noisy_w, &mut rng)
        {
            noisy_w = elong;
            ops_set.insert(NoiseChannel::Elongation);
            elong_used = true;
            word_mutated = true;
        }

        // Channel 4: Vowel drop (consonant skeleton).
        if !word_mutated
            && do_vowel_drop
            && !vdrop_used
            && rng.next_f64() < 0.25
            && let Some(vdrop) = apply_vowel_drop_noise(&noisy_w, &mut rng)
        {
            let is_strict = analyzer.is_some_and(|az| {
                !az.analyze_with_mode(&vdrop, AnalysisMode::Strict)
                    .is_empty()
            });
            if !is_strict {
                noisy_w = vdrop;
                ops_set.insert(NoiseChannel::VowelDrop);
                vdrop_used = true;
                word_mutated = true;
            }
        }

        // Channel 5: Typo (OOV single edit: transposition, deletion, Q-key, voicing, insertion).
        if !word_mutated
            && do_typo
            && !typo_used
            && rng.next_f64() < 0.22
            && let Some(typo) = apply_simple_typo_noise(&noisy_w, &mut rng)
        {
            let is_strict = analyzer
                .is_some_and(|az| !az.analyze_with_mode(&typo, AnalysisMode::Strict).is_empty());
            if !is_strict {
                noisy_w = typo;
                ops_set.insert(NoiseChannel::Typo);
                typo_used = true;
            }
        }

        // Channel 1: Deasciification (100% / 50% / 25% word-level fold + intra-word partial drops).
        if has_turkish_diacritic(&noisy_w) {
            if diac_prob > 0.0 && (diac_prob >= 1.0 || rng.next_f64() < diac_prob) {
                let folded = fold_diacritics_keep_case(&noisy_w);
                if folded != noisy_w {
                    noisy_w = folded;
                    ops_set.insert(NoiseChannel::Deascii);
                }
            } else if do_partial_diac
                && rng.next_f64() < 0.55
                && let Some(part) = fold_partial_diacritics_word(&noisy_w, &mut rng)
            {
                noisy_w = part;
                ops_set.insert(NoiseChannel::Deascii);
            }
        }

        let idx = noisy_tokens.len();
        noisy_tokens.push(noisy_w);
        spans.push(AlignedSpan {
            src_start: idx,
            src_end: idx + 1,
            gold_target: gold_w,
        });
        i += 1;
        word_pos += 1;
    }

    AlignedSyntheticExample {
        noisy_tokens,
        spans,
        ops: ops_set.into_iter().collect(),
    }
}

// ============================================================================
// Section 3: Stage 1 Streaming Corpus Statistics (S0, S1, S3, S5, S6)
// ============================================================================

#[derive(Default, Clone)]
struct UniAcc {
    total: u64,
    lower: u64,
    title: u64,
    upper: u64,
    mixed: u64,
    apos_proper: u64,
}

#[derive(Clone, Debug)]
struct TrainConfig {
    train_path: Option<PathBuf>,
    dev_path: Option<PathBuf>,
    trmor_path: Option<PathBuf>,
    work_dir: PathBuf,
    output_path: PathBuf,
    manifest_path: Option<PathBuf>,
    compile_only: bool,
    resume_stage3: bool,
    eval_dev_only: bool,
    write_manifest: bool,
    seed: u64,
    max_unigrams: usize,
    max_bigrams: usize,
    max_skeletons: usize,
    max_char_weights: usize,
    max_deasc_sparse: usize,
    max_norm_sparse: usize,
    s2_words: usize,
    s2_epochs: usize,
    s4_sents: usize,
    s4_epochs: usize,
    s7_sents: usize,
    s7_epochs: usize,
    mira_c_s4: f64,
    mira_c_s7: f64,
    dev_sents: usize,
    max_train_lines: Option<usize>,
    eval_spell_dev: bool,
}

impl Default for TrainConfig {
    fn default() -> Self {
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        Self {
            train_path: None,
            dev_path: None,
            trmor_path: None,
            work_dir: PathBuf::from(format!("{home}/.cache/kokek-deney/norm-train")),
            output_path: PathBuf::from("crates/kokek-norm/data/norm.kkn1"),
            manifest_path: Some(PathBuf::from("crates/kokek-norm/data/NORM.sha256")),
            compile_only: false,
            resume_stage3: false,
            eval_dev_only: false,
            write_manifest: false,
            seed: DEFAULT_SEED,
            max_unigrams: 220_000,
            max_bigrams: 350_000,
            max_skeletons: 30_000,
            max_char_weights: 40_000,
            max_deasc_sparse: 85_000,
            max_norm_sparse: 85_000,
            s2_words: 300_000,
            s2_epochs: 7,
            s4_sents: 280_000,
            s4_epochs: 4,
            s7_sents: 200_000,
            s7_epochs: 4,
            mira_c_s4: 0.06,
            mira_c_s7: 0.06,
            dev_sents: 3_000,
            max_train_lines: None,
            eval_spell_dev: false,
        }
    }
}

/// Reads clean sentences from `TrMor2018` (`trmor2018.train`), STRICTLY honoring the document split:
/// - `include_train`: `doc_idx % 10 < 8`
/// - `include_dev`: `doc_idx % 10 == 8`
/// - `doc_idx % 10 == 9` (LOCKED TEST) is ALWAYS EXCLUDED!
fn read_trmor_sentences(
    path: &Path,
    include_train: bool,
    include_dev: bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    reject_forbidden_corpus_path(path)?;
    let f = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let reader = BufReader::new(f);

    let mut train_sents = Vec::new();
    let mut dev_sents = Vec::new();
    let mut doc_count = 0usize;
    let mut active_doc = 0usize;
    let mut cur_toks: Vec<String> = Vec::new();

    let flush = |cur: &mut Vec<String>,
                 active_doc: usize,
                 train_out: &mut Vec<String>,
                 dev_out: &mut Vec<String>| {
        if cur.is_empty() {
            return;
        }
        let bucket = active_doc % 10;
        if bucket < 8 && include_train {
            train_out.push(cur.join(" "));
        } else if bucket == 8 && include_dev {
            dev_out.push(cur.join(" "));
        }
        // bucket == 9 is NEVER read or stored by egit_norm!
        cur.clear();
    };

    for line_res in reader.lines() {
        let raw = line_res.map_err(|e| format!("read error {}: {e}", path.display()))?;
        let line = raw.trim_end_matches('\r');
        if line.starts_with("<CORPUS") || line.starts_with("<DOC") {
            check_path_string_leakage(line)?;
            flush(&mut cur_toks, active_doc, &mut train_sents, &mut dev_sents);
            if line.starts_with("<DOC") {
                active_doc = doc_count;
                doc_count += 1;
            }
            continue;
        }
        if line.starts_with("<S") || line.starts_with("</S>") || line.starts_with("</DOC>") {
            flush(&mut cur_toks, active_doc, &mut train_sents, &mut dev_sents);
            continue;
        }
        if line.starts_with('<') || line.trim().is_empty() {
            continue;
        }
        let bucket = active_doc % 10;
        if bucket == 9 {
            continue;
        }
        if (bucket < 8 && !include_train) || (bucket == 8 && !include_dev) {
            continue;
        }
        if let Some(surf) = line.split('\t').next()
            && !surf.is_empty()
        {
            cur_toks.push(surf.to_owned());
        }
    }
    flush(&mut cur_toks, active_doc, &mut train_sents, &mut dev_sents);
    Ok((train_sents, dev_sents))
}

fn has_common_pos_strict(analyzer: &Analyzer, word: &str) -> bool {
    analyzer
        .analyze_with_mode(word, AnalysisMode::Strict)
        .iter()
        .any(|a| {
            !analyzer.is_vulgar_analysis(a) && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
        })
}

fn has_verified_proper_strict(analyzer: &Analyzer, word: &str) -> bool {
    analyzer
        .analyze_with_mode(word, AnalysisMode::Strict)
        .iter()
        .any(|a| {
            !analyzer.is_vulgar_analysis(a)
                && a.pos == Pos::ProperNoun
                && analyzer
                    .proper_headword(&a.root)
                    .is_some_and(|h| h.verified)
        })
}

fn is_vulgar_only(analyzer: &Analyzer, word: &str) -> bool {
    let strict = analyzer.analyze_with_mode(word, AnalysisMode::Strict);
    let has_vulgar = strict.iter().any(|a| analyzer.is_vulgar_analysis(a));
    if !has_vulgar {
        return false;
    }
    !strict.iter().any(|a| {
        !analyzer.is_vulgar_analysis(a) && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
    })
}

fn is_sentence_boundary_punct(text: &str) -> bool {
    text.starts_with('.') || matches!(text, "!" | "?" | "…")
}

/// Extracts word segments from a line exactly matching `deasciify_text` / `normalize_detailed`.
fn line_word_segments<'a>(text: &'a str, out: &mut Vec<Vec<&'a str>>) {
    out.clear();
    let toks = scan_protected_tokens(text);
    let mut cur: Vec<&'a str> = Vec::new();
    for tok in toks {
        match tok.class {
            TokenClass::Word => cur.push(tok.text),
            TokenClass::Protected => {
                if is_sentence_boundary_punct(tok.text) && !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
}

/// Checks if a sentence segment looks like an ALL-CAPS header or Title-Case menu/headline.
fn segment_casing_quality(seg: &[&str]) -> (bool, bool) {
    if seg.len() < 3 {
        return (false, false);
    }
    let mut upper_n = 0usize;
    let mut title_n = 0usize;
    for &w in seg {
        if w.chars().count() >= 2 && is_all_uppercase(w) {
            upper_n += 1;
        } else if is_title_case(w) {
            title_n += 1;
        }
    }
    let is_shouting = upper_n * 10 >= seg.len() * 6;
    let is_title_headline = seg.len() >= 4 && title_n * 10 >= seg.len() * 7;
    (is_shouting, is_title_headline)
}

/// Returns `true` when `line` contains zero explicit Turkish diacritics, at least 4 alphabetic
/// words, and at least 2 words that fail `Strict` Turkish morphology (common POS / verified
/// proper) yet parse under `Flexible` with a Turkish diacritic surface — identifying ASCII-folded
/// Turkish web sentences that pollute `S0`/`S1`/`S2` counts.
fn is_ascii_folded_turkish_web_line(analyzer: &Analyzer, line: &str) -> bool {
    if has_turkish_diacritic(line) {
        return false;
    }
    let mut alpha_words = 0usize;
    let mut turkish_parseable = 0usize;
    let mut oov_flex_diac_hits = 0usize;
    for tok in scan_protected_tokens(line) {
        if tok.class != TokenClass::Word {
            continue;
        }
        let w = tok.text;
        if w.len() > 48 || !w.chars().any(char::is_alphabetic) {
            continue;
        }
        alpha_words += 1;
        if has_common_pos_strict(analyzer, w) || has_verified_proper_strict(analyzer, w) {
            turkish_parseable += 1;
            continue;
        }
        if w.chars().count() < 2 || !w.chars().any(is_ascii_ambiguous_char) {
            continue;
        }
        let flex = analyzer.analyze_with_mode(w, AnalysisMode::Flexible);
        let has_diac_twin = flex.iter().any(|a| {
            if analyzer.is_vulgar_analysis(a) || a.pos == Pos::Abbreviation {
                return false;
            }
            let ok_pos = a.pos != Pos::ProperNoun
                || analyzer
                    .proper_headword(&a.root)
                    .is_some_and(|h| h.verified);
            if !ok_pos {
                return false;
            }
            let rendered = analyzer.render_analysis_surface(w, a);
            has_turkish_diacritic(&rendered)
        });
        if has_diac_twin {
            turkish_parseable += 1;
            oov_flex_diac_hits += 1;
        }
    }
    alpha_words >= 4 && oov_flex_diac_hits >= 2 && turkish_parseable * 10 >= alpha_words * 6
}

/// Deterministically sorts mined `S6` split candidates by `(count desc, fused asc)` BEFORE
/// inserting up to `cap`, eliminating any `HashMap` iteration order dependence.
fn select_deterministic_s6_splits(
    seed_splits: &BTreeMap<String, String>,
    mined_candidates: &mut [(u32, String, String)],
    cap: usize,
    validate_folded: impl Fn(&str, &str) -> bool,
) -> BTreeMap<String, String> {
    let mut split_map = seed_splits.clone();
    mined_candidates.sort_unstable_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    for (_, fused, target) in mined_candidates.iter() {
        if split_map.len() >= cap {
            break;
        }
        if split_map.contains_key(fused) {
            continue;
        }
        split_map.insert(fused.clone(), target.clone());
        if split_map.len() >= cap {
            break;
        }
        let folded = ascii_katla(fused);
        if folded != *fused && !split_map.contains_key(&folded) && validate_folded(&folded, target)
        {
            split_map.insert(folded, target.clone());
        }
    }
    split_map
}

#[derive(Default)]
struct Stage1Result {
    unigrams: Vec<UnigramInput>,
    uni_logp_min: f32,
    uni_logp_max: f32,
    bigrams: Vec<BigramInput>,
    foreign_keep: Vec<String>,
    brands: Vec<(String, String)>,
    consonant_skeletons: Vec<(String, Vec<String>)>,
    splits: Vec<(String, String)>,
    merges: Vec<(String, String, String)>,
    total_tokens: u64,
    total_lines: u64,
    /// Word counts for Stage 2 S2 sampling.
    word_counts: Vec<(String, u64)>,
}

/// Decides whether token `w` (observed `acc_total` times in FineWeb-2) should be purged as web
/// noise from `S0`, `S1`, and `S5`.
///
/// Order of checks (critical to purge `Strict`-parseable web-noise leaks):
/// 1. Never purge curated/mined `S3` foreign-keep words or canonical brands/acronyms.
/// 2. Purge `SEED_TDK_SPLITS` keys (`herşey`, `birşey`, `tabiki`, ...) **BEFORE** checking
///    `has_common_pos_strict`.
/// 3. For non-`Strict` OOV words: purge non-soft `informal_rewrites` and ASCII-ambiguous tokens
///    whose `Flexible` Turkish diacritic twin is `>= 5x` more frequent.
/// 4. For `Strict`-parseable ASCII-ambiguous words (`len >= 3`, not verified proper nouns): purge
///    web-noise decoys (`simdi` vs `şimdi`, `aksam` vs `akşam`, `baska` vs `başka`, `kitabi` vs
///    `kitabı`) whose non-circumflex `Flexible` Turkish diacritic twin is `>= 30x` more frequent,
///    leaving genuine Turkish homographs (`kar`/`kâr`, `yas`/`yaş`, `tas`/`taş`, `tur`/`tür`,
///    `es`/`eş`) completely intact.
fn should_purge_web_noise_token(
    analyzer: &Analyzer,
    w: &str,
    acc_total: u64,
    is_foreign: bool,
    is_brand: bool,
    seed_split_keys: &HashSet<&str>,
    word_count_lookup: &HashMap<String, u64>,
) -> bool {
    if acc_total < 2 || is_foreign || is_brand {
        return false;
    }
    if seed_split_keys.contains(w) {
        return true;
    }
    let is_verified_proper = has_verified_proper_strict(analyzer, w);
    let is_strict = has_common_pos_strict(analyzer, w) || is_verified_proper;

    if !is_strict {
        if analyzer
            .informal_rewrites(w)
            .iter()
            .any(|r| !r.soft_homograph)
        {
            return true;
        }
        if w.chars().any(is_ascii_ambiguous_char) {
            let flex = analyzer.analyze_with_mode(w, AnalysisMode::Flexible);
            let has_5x_diac_twin = flex.iter().any(|a| {
                if analyzer.is_vulgar_analysis(a) || a.pos == Pos::Abbreviation {
                    return false;
                }
                let ok_pos = a.pos != Pos::ProperNoun
                    || analyzer
                        .proper_headword(&a.root)
                        .is_some_and(|h| h.verified);
                if !ok_pos {
                    return false;
                }
                let r = kucult(&analyzer.render_analysis_surface(w, a));
                r != *w
                    && word_count_lookup
                        .get(&r)
                        .copied()
                        .is_some_and(|rc| rc >= acc_total.saturating_mul(5))
            });
            if has_5x_diac_twin {
                return true;
            }
        }
        return false;
    }

    // Strict-parseable ASCII-ambiguous web-noise decoys (`simdi`, `aksam`, `baska`, `kitabi`, ...):
    // purge only when a non-circumflex Flexible diacritic twin is >= 30x more frequent in S0.
    if !is_verified_proper && w.chars().count() >= 3 && w.chars().any(is_ascii_ambiguous_char) {
        let w_no_circ = strip_circumflex(w);
        let flex = analyzer.analyze_with_mode(w, AnalysisMode::Flexible);
        let has_30x_diac_twin = flex.iter().any(|a| {
            if analyzer.is_vulgar_analysis(a) || a.pos == Pos::Abbreviation {
                return false;
            }
            let ok_pos = a.pos != Pos::ProperNoun
                || analyzer
                    .proper_headword(&a.root)
                    .is_some_and(|h| h.verified);
            if !ok_pos {
                return false;
            }
            let r = kucult(&analyzer.render_analysis_surface(w, a));
            r != *w
                && strip_circumflex(&r) != w_no_circ
                && word_count_lookup
                    .get(&r)
                    .copied()
                    .is_some_and(|rc| rc >= acc_total.saturating_mul(30))
        });
        if has_30x_diac_twin {
            return true;
        }
    }

    false
}

fn run_stage1_streaming_stats(
    cfg: &TrainConfig,
    analyzer: &Analyzer,
    train_path: &Path,
    trmor_train_sents: &[String],
) -> Result<Stage1Result, String> {
    let t0 = Instant::now();
    reject_forbidden_corpus_path(train_path)?;

    // Parallel deterministic Pass 1A: read batches of 160k lines, process across 8 threads,
    // merge counts deterministically (integer sums are exact and order-independent).
    let n_threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
        .clamp(1, 8);
    let batch_lines_cap = 160_000usize;
    let mut uni_map: HashMap<String, UniAcc> = HashMap::with_capacity(800_000);
    let mut total_tokens = 0u64;
    let mut total_lines = 0u64;
    let mut skipped_ascii_lines = 0u64;

    let count_chunk_pass1 = |lines: &[String]| -> (HashMap<String, UniAcc>, u64, u64) {
        let local_az = Analyzer::new();
        let mut local_map: HashMap<String, UniAcc> = HashMap::with_capacity(120_000);
        let mut local_toks = 0u64;
        let mut local_skipped = 0u64;
        for line in lines {
            if is_ascii_folded_turkish_web_line(&local_az, line) {
                local_skipped += 1;
                continue;
            }
            let norm_line = normalize_curly_apostrophes(line);
            let mut segs: Vec<Vec<&str>> = Vec::with_capacity(2);
            line_word_segments(&norm_line, &mut segs);
            for seg in &segs {
                let (is_shouting, is_title_headline) = segment_casing_quality(seg);
                for (pos, &tok) in seg.iter().enumerate() {
                    if tok.len() > 64 {
                        continue;
                    }
                    local_toks += 1;
                    let lo = lm_lower_token(tok);
                    if lo.is_empty() {
                        continue;
                    }
                    let entry = local_map.entry(lo).or_default();
                    entry.total += 1;

                    if pos > 0 && !is_shouting && !is_title_headline {
                        if is_all_lowercase(tok) {
                            entry.lower += 1;
                        } else if is_title_case(tok) {
                            entry.title += 1;
                        } else if tok.chars().count() >= 2 && is_all_uppercase(tok) {
                            entry.upper += 1;
                        } else if is_mixed_case(tok) {
                            entry.mixed += 1;
                        }
                    } else if is_mixed_case(tok) && !is_shouting {
                        entry.mixed += 1;
                    }

                    if let Some((stem, tail)) = split_apostrophe(tok)
                        && stem.chars().next().is_some_and(char::is_uppercase)
                        && tail.chars().all(char::is_alphabetic)
                        && !is_shouting
                    {
                        let stem_lo = lm_lower_token(stem);
                        if !stem_lo.is_empty() {
                            local_map.entry(stem_lo).or_default().apos_proper += 1;
                        }
                    }
                }
            }
        }
        (local_map, local_toks, local_skipped)
    };

    let merge_uni = |dst: &mut HashMap<String, UniAcc>, src: HashMap<String, UniAcc>| {
        for (k, v) in src {
            let e = dst.entry(k).or_default();
            e.total += v.total;
            e.lower += v.lower;
            e.title += v.title;
            e.upper += v.upper;
            e.mixed += v.mixed;
            e.apos_proper += v.apos_proper;
        }
    };

    let flush_pass1_batch = |batch: &[String],
                             uni_map: &mut HashMap<String, UniAcc>,
                             total_tokens: &mut u64,
                             skipped_ascii_lines: &mut u64|
     -> Result<(), String> {
        if batch.is_empty() {
            return Ok(());
        }
        let chunk_sz = batch.len().div_ceil(n_threads).max(1);
        let mut parts: Vec<(HashMap<String, UniAcc>, u64, u64)> = Vec::new();
        std::thread::scope(|scope| -> Result<(), String> {
            let mut handles = Vec::new();
            for chunk in batch.chunks(chunk_sz) {
                handles.push(scope.spawn(move || count_chunk_pass1(chunk)));
            }
            for h in handles {
                let res = h
                    .join()
                    .map_err(|_| "Stage 1A worker thread panicked".to_owned())?;
                parts.push(res);
            }
            Ok(())
        })?;
        for (m, t, sk) in parts {
            *total_tokens += t;
            *skipped_ascii_lines += sk;
            merge_uni(uni_map, m);
        }
        if uni_map.len() > 2_500_000 {
            uni_map.retain(|_, a| a.total >= 3);
            if uni_map.len() > 2_000_000 {
                uni_map.retain(|_, a| a.total >= 5);
            }
        }
        Ok(())
    };

    // Pass 1A: Stream FineWeb-2 train.txt (+ optional TrMor2018 train b%10<8).
    {
        let f = File::open(train_path)
            .map_err(|e| format!("cannot open {}: {e}", train_path.display()))?;
        let reader = BufReader::with_capacity(512 * 1024, f);
        let mut batch: Vec<String> = Vec::with_capacity(batch_lines_cap);
        for line_res in reader.lines() {
            let line = line_res.map_err(|e| format!("read error: {e}"))?;
            total_lines += 1;
            batch.push(line);
            if batch.len() >= batch_lines_cap {
                flush_pass1_batch(
                    &batch,
                    &mut uni_map,
                    &mut total_tokens,
                    &mut skipped_ascii_lines,
                )?;
                batch.clear();
            }
            if let Some(cap) = cfg.max_train_lines
                && (total_lines as usize) >= cap
            {
                break;
            }
        }
        flush_pass1_batch(
            &batch,
            &mut uni_map,
            &mut total_tokens,
            &mut skipped_ascii_lines,
        )?;
    }
    flush_pass1_batch(
        trmor_train_sents,
        &mut uni_map,
        &mut total_tokens,
        &mut skipped_ascii_lines,
    )?;

    eprintln!(
        "[Stage 1A] streamed {} lines (skipped {} ASCII-folded Turkish web lines), {} tokens, {} unique unigrams in {:.2}s",
        total_lines,
        skipped_ascii_lines,
        total_tokens,
        uni_map.len(),
        t0.elapsed().as_secs_f64()
    );

    // Deterministic sort of all unigrams by (total desc, word asc).
    let mut ranked_uni: Vec<(String, UniAcc)> = uni_map.into_iter().collect();
    ranked_uni.sort_unstable_by(|a, b| b.1.total.cmp(&a.1.total).then_with(|| a.0.cmp(&b.0)));

    // Build ascii_katla group counts across top 400k words to detect foreign-keep vs diacritic twins.
    let mut ascii_group_totals: HashMap<String, u64> = HashMap::with_capacity(250_000);
    let mut word_count_lookup: HashMap<String, u64> = HashMap::with_capacity(300_000);
    for (w, acc) in ranked_uni.iter().take(400_000) {
        if acc.total < 2 {
            break;
        }
        *ascii_group_totals.entry(ascii_katla(w)).or_insert(0) += acc.total;
        word_count_lookup.insert(w.clone(), acc.total);
    }

    // Build S3: Foreign-Keep Set + Canonical Mixed-Case Brands / Acronyms BEFORE web-noise purge
    // and Pass 1B bigram vocabulary construction so legitimate foreign/brand tokens stay protected.
    let mut foreign_set: BTreeSet<String> = BTreeSet::new();
    let mut brand_map: BTreeMap<String, String> = BTreeMap::new();

    // Curated canonical brands and acronyms are inserted directly (so `abd`, `ab`, `nato`, `mit`,
    // `yök`, `gs`, `fb`, `bm`, `ts`, `abb`, etc. are not silently dropped by archaic common-noun
    // dictionary entries); runtime lowercase common-word guards protect `"mit"` when lowercase.
    for &(k, v) in SEED_BRANDS {
        brand_map.insert(k.to_owned(), v.to_owned());
    }

    // Ultra-strict corpus-mined ALL-CAPS ASCII acronyms (len 3..=5, upper_ratio >= 0.94, count >= 400,
    // pure ASCII lowercase key, zero Turkish common-POS or Flexible diacritic twin collision).
    let has_freq_turkish_flex_twin = |w: &str| -> bool {
        let flex = analyzer.analyze_with_mode(w, AnalysisMode::Flexible);
        flex.iter().any(|a| {
            if analyzer.is_vulgar_analysis(a)
                || matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
            {
                return false;
            }
            let r = kucult(&analyzer.render_analysis_surface(w, a));
            r != *w && word_count_lookup.get(&r).copied().unwrap_or(0) >= 20
        })
    };

    for (w, acc) in ranked_uni.iter().take(120_000) {
        if brand_map.len() >= 200 {
            break;
        }
        if acc.total < 400 || !w.is_ascii() || !w.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        let clen = w.len();
        if !(3..=5).contains(&clen) || brand_map.contains_key(w) {
            continue;
        }
        let cased_tot = acc.lower + acc.title + acc.upper + acc.mixed;
        if cased_tot < 200 || acc.upper * 100 < cased_tot * 94 {
            continue;
        }
        if has_common_pos_strict(analyzer, w)
            || has_verified_proper_strict(analyzer, w)
            || has_freq_turkish_flex_twin(w)
        {
            continue;
        }
        let vowel_n = w
            .bytes()
            .filter(|b| matches!(b, b'a' | b'e' | b'i' | b'o' | b'u'))
            .count();
        if vowel_n >= 2 {
            continue;
        }
        let upper = w.to_ascii_uppercase();
        brand_map.insert(w.clone(), upper);
    }

    // Seed foreign-keep words: strictly reject ANY word that has a Turkish common-POS Strict parse,
    // a Tier-2 verified proper noun parse, or a frequent Turkish Flexible diacritic twin!
    for &fw in SEED_FOREIGN_KEEP {
        if fw.len() < 3 || brand_map.contains_key(fw) {
            continue;
        }
        if has_common_pos_strict(analyzer, fw)
            || has_verified_proper_strict(analyzer, fw)
            || has_freq_turkish_flex_twin(fw)
        {
            continue;
        }
        let group_tot = ascii_group_totals.get(fw).copied().unwrap_or(0);
        let exact_c = word_count_lookup.get(fw).copied().unwrap_or(0);
        if group_tot == 0 || exact_c * 100 >= group_tot * 90 {
            foreign_set.insert(fw.to_owned());
        }
    }

    // Corpus-mined foreign-keep words from FineWeb-2 (strictly ASCII, non-Turkish, >=95% ASCII share).
    let has_foreign_ortho_cue = |w: &str| -> bool {
        if w.bytes().any(|b| matches!(b, b'q' | b'w' | b'x')) {
            return true;
        }
        for pat in [
            "sh", "ch", "th", "ph", "ck", "gh", "oo", "ee", "tion", "ment", "ness", "ing", "able",
            "ible", "ious",
        ] {
            if w.contains(pat) {
                return true;
            }
        }
        false
    };
    for (w, acc) in ranked_uni.iter().take(180_000) {
        if foreign_set.len() >= 4_000 {
            break;
        }
        if acc.total < 25 || w.len() < 3 || w.len() > 24 || !w.is_ascii() {
            continue;
        }
        if !w.bytes().all(|b| b.is_ascii_lowercase()) || brand_map.contains_key(w) {
            continue;
        }
        if !has_foreign_ortho_cue(w) {
            continue;
        }
        let cased_tot = acc.lower + acc.title + acc.upper;
        if cased_tot > 0 && acc.title * 100 > cased_tot * 75 {
            continue;
        }
        if has_common_pos_strict(analyzer, w)
            || has_verified_proper_strict(analyzer, w)
            || has_freq_turkish_flex_twin(w)
        {
            continue;
        }
        let group_tot = ascii_group_totals.get(w).copied().unwrap_or(acc.total);
        if acc.total * 100 < group_tot * 95 {
            continue;
        }
        foreign_set.insert(w.clone());
    }

    // Purge web noise (fused TDK split keys `herşey`/`tabiki`, non-Strict OOV ASCII-folded twins
    // `cok`/`icin`/`degil`/`guzel`, informal spellings `valla`/`slm`/`saol`/`herkez`/`yanlız`, AND
    // Strict-parseable ASCII web-noise decoys `simdi`/`aksam`/`baska`/`kitabi` with >=30x diacritic
    // twin ratio) from S0, S1, and S5 before Pass 1B!
    let seed_split_keys: HashSet<&str> = SEED_TDK_SPLITS.iter().map(|&(k, _)| k).collect();
    let mut purged_web_noise: HashSet<String> = HashSet::new();
    for (w, acc) in ranked_uni.iter().take(cfg.max_unigrams + 120_000) {
        if should_purge_web_noise_token(
            analyzer,
            w,
            acc.total,
            foreign_set.contains(w.as_str()),
            brand_map.contains_key(w.as_str()),
            &seed_split_keys,
            &word_count_lookup,
        ) {
            purged_web_noise.insert(w.clone());
        }
    }
    let purged_count = purged_web_noise.len();
    ranked_uni.retain(|(w, _)| !purged_web_noise.contains(w));
    eprintln!(
        "[Stage 1A-clean] purged {} polluted web-noise tokens from S0/S1/S5 vocab",
        purged_count
    );

    // Build vocabulary ID map for Pass 1B bigram counting (top 160k clean words + "<s>" = ID 0).
    let bi_vocab_cap = cfg.max_unigrams.min(160_000);
    let mut id_to_word: Vec<String> = Vec::with_capacity(bi_vocab_cap + 1);
    let mut word_to_id: HashMap<String, u32> = HashMap::with_capacity(bi_vocab_cap + 1);
    id_to_word.push("<s>".to_owned());
    word_to_id.insert("<s>".to_owned(), 0);
    for (w, acc) in ranked_uni.iter().take(bi_vocab_cap) {
        if acc.total < 3 || w == "<s>" {
            continue;
        }
        let id = id_to_word.len() as u32;
        id_to_word.push(w.clone());
        word_to_id.insert(w.clone(), id);
    }

    // Pass 1B: Parallel deterministic bigram counting packed into u64 = (prev_id << 32) | curr_id.
    let t1b = Instant::now();
    let mut bi_counts: HashMap<u64, u32> = HashMap::with_capacity(4_000_000);
    let mut prev_totals: Vec<u64> = vec![0; id_to_word.len()];
    let mut lines_p2 = 0u64;

    let count_chunk_pass2 = |lines: &[String], w2i: &HashMap<String, u32>| -> HashMap<u64, u32> {
        let local_az = Analyzer::new();
        let mut local_bi: HashMap<u64, u32> = HashMap::with_capacity(250_000);
        for line in lines {
            if is_ascii_folded_turkish_web_line(&local_az, line) {
                continue;
            }
            let norm_line = normalize_curly_apostrophes(line);
            let mut segs: Vec<Vec<&str>> = Vec::with_capacity(2);
            line_word_segments(&norm_line, &mut segs);
            for seg in &segs {
                let mut prev_id = 0u32; // "<s>"
                for &tok in seg {
                    let lo = lm_lower_token(tok);
                    if let Some(&curr_id) = w2i.get(&lo) {
                        if prev_id != u32::MAX {
                            let key = (u64::from(prev_id) << 32) | u64::from(curr_id);
                            let entry = local_bi.entry(key).or_insert(0);
                            *entry = entry.saturating_add(1);
                        }
                        prev_id = curr_id;
                    } else {
                        prev_id = u32::MAX;
                    }
                }
            }
        }
        local_bi
    };

    let flush_pass2_batch = |batch: &[String],
                             bi_counts: &mut HashMap<u64, u32>,
                             prev_totals: &mut [u64]|
     -> Result<(), String> {
        if batch.is_empty() {
            return Ok(());
        }
        let chunk_sz = batch.len().div_ceil(n_threads).max(1);
        let mut parts: Vec<HashMap<u64, u32>> = Vec::new();
        std::thread::scope(|scope| -> Result<(), String> {
            let mut handles = Vec::new();
            for chunk in batch.chunks(chunk_sz) {
                let w2i = &word_to_id;
                handles.push(scope.spawn(move || count_chunk_pass2(chunk, w2i)));
            }
            for h in handles {
                let res = h
                    .join()
                    .map_err(|_| "Stage 1B worker thread panicked".to_owned())?;
                parts.push(res);
            }
            Ok(())
        })?;
        for local_bi in parts {
            for (k, c) in local_bi {
                let p = (k >> 32) as usize;
                if p < prev_totals.len() {
                    prev_totals[p] += u64::from(c);
                }
                let entry = bi_counts.entry(k).or_insert(0);
                *entry = entry.saturating_add(c);
            }
        }
        if bi_counts.len() > 18_000_000 {
            bi_counts.retain(|_, &mut c| c >= 3);
            if bi_counts.len() > 15_000_000 {
                bi_counts.retain(|_, &mut c| c >= 5);
            }
        }
        Ok(())
    };

    {
        let f = File::open(train_path)
            .map_err(|e| format!("cannot open {}: {e}", train_path.display()))?;
        let reader = BufReader::with_capacity(512 * 1024, f);
        let mut batch: Vec<String> = Vec::with_capacity(batch_lines_cap);
        for line_res in reader.lines() {
            let line = line_res.map_err(|e| format!("read error: {e}"))?;
            lines_p2 += 1;
            batch.push(line);
            if batch.len() >= batch_lines_cap {
                flush_pass2_batch(&batch, &mut bi_counts, &mut prev_totals)?;
                batch.clear();
            }
            if let Some(cap) = cfg.max_train_lines
                && (lines_p2 as usize) >= cap
            {
                break;
            }
        }
        flush_pass2_batch(&batch, &mut bi_counts, &mut prev_totals)?;
    }
    flush_pass2_batch(trmor_train_sents, &mut bi_counts, &mut prev_totals)?;

    // Keep bigrams with count >= 2 for KN continuation statistics.
    bi_counts.retain(|_, &mut c| c >= 2);
    let total_unique_bi = bi_counts.len() as u64;
    let mut prev_unique_followers: Vec<u64> = vec![0; id_to_word.len()];
    let mut cont_curr_counts: Vec<u64> = vec![0; id_to_word.len()];
    for &key in bi_counts.keys() {
        let p = (key >> 32) as usize;
        let c = (key & 0xFFFF_FFFF) as usize;
        if p < prev_unique_followers.len() && c < cont_curr_counts.len() {
            prev_unique_followers[p] += 1;
            cont_curr_counts[c] += 1;
        }
    }

    eprintln!(
        "[Stage 1B] counted {} unique bigrams (c>=2) in {:.2}s",
        total_unique_bi,
        t1b.elapsed().as_secs_f64()
    );

    // Build S0 unigrams + CasingRole (top max_unigrams clean words).
    let stopword_set: HashSet<&str> = TURKISH_STOPWORDS.iter().copied().collect();
    let total_tok_f = (total_tokens.max(1)) as f64;
    let kept_uni_len = ranked_uni.len().min(cfg.max_unigrams);
    let mut raw_unigrams: Vec<(String, f32, u16)> = Vec::with_capacity(kept_uni_len + 64);
    let mut uni_logp_min = f32::INFINITY;
    let mut uni_logp_max = f32::NEG_INFINITY;

    for (w, acc) in ranked_uni.iter().take(kept_uni_len) {
        if acc.total == 0 {
            continue;
        }
        let lp = ((acc.total as f64) / total_tok_f).ln() as f32;
        if lp < uni_logp_min {
            uni_logp_min = lp;
        }
        if lp > uni_logp_max {
            uni_logp_max = lp;
        }
        let mut flags = 0u16;
        if stopword_set.contains(w.as_str()) {
            flags |= CasingRole::FLAG_STOPWORD;
        }
        if foreign_set.contains(w.as_str()) {
            flags |= CasingRole::FLAG_FOREIGN_KEEP;
        }
        if w.is_ascii() {
            let grp = ascii_group_totals.get(w).copied().unwrap_or(acc.total);
            if acc.total * 100 >= grp * 85 {
                flags |= CasingRole::FLAG_ASCII_CLEAN;
            }
        }
        let cased_tot = acc.lower + acc.title + acc.upper;
        if acc.apos_proper >= 3 && cased_tot > 0 && acc.title * 100 >= cased_tot * 60 {
            flags |= CasingRole::FLAG_APOSTROPHE_PROPER;
        }
        let role = pack_casing_role(acc.lower, acc.title, acc.upper, flags);
        raw_unigrams.push((w.clone(), lp, role.raw()));
    }
    if !uni_logp_min.is_finite() {
        uni_logp_min = -15.0;
        uni_logp_max = -2.0;
    } else {
        uni_logp_min -= 1.0; // OOV backoff sits 1.0 nat below rarest kept word
        if (uni_logp_max - uni_logp_min) < 2.0 {
            uni_logp_max = uni_logp_min + 2.0;
        }
    }
    let unigrams: Vec<UnigramInput> = raw_unigrams
        .into_iter()
        .map(|(word, logp, casing_role)| UnigramInput {
            word,
            logp,
            casing_role,
        })
        .collect();

    // Build S1 KN-entropy-pruned bigrams.
    let mut scored_bigrams: Vec<(f64, u32, u32, f32)> =
        Vec::with_capacity(bi_counts.len().min(2_000_000));
    for (&key, &cnt) in &bi_counts {
        let p = (key >> 32) as usize;
        let c = (key & 0xFFFF_FFFF) as usize;
        if p >= id_to_word.len() || c >= id_to_word.len() {
            continue;
        }
        let curr_w = &id_to_word[c];
        let curr_cnt = word_count_lookup.get(curr_w).copied().unwrap_or(1);
        let uni_p = (curr_cnt as f64) / total_tok_f;
        let lift = compute_kn_bigram_lift(
            u64::from(cnt),
            prev_totals[p],
            cont_curr_counts[c],
            total_unique_bi,
            prev_unique_followers[p],
            uni_p,
            DEFAULT_KN_DISCOUNT,
        );
        let gain = f64::from(cnt) * f64::from((lift - DEFAULT_BI_MISSING_PENALTY).abs());
        if gain > 0.5 {
            scored_bigrams.push((gain, p as u32, c as u32, lift));
        }
    }
    scored_bigrams.sort_unstable_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    scored_bigrams.truncate(cfg.max_bigrams);
    let bigrams: Vec<BigramInput> = scored_bigrams
        .into_iter()
        .map(|(_, p, c, lift)| BigramInput {
            prev: id_to_word[p as usize].clone(),
            curr: id_to_word[c as usize].clone(),
            lift,
        })
        .collect();

    // Build S5 consonant-skeleton index (top max_skeletons keys, up to 4 targets/key, purely
    // corpus-mined by frequency with zero hardcoded word force-list).
    let mut skel_map: BTreeMap<String, Vec<(u64, String)>> = BTreeMap::new();
    for (w, acc) in ranked_uni.iter().take(420_000) {
        if acc.total < 4 || w.chars().count() < 4 || !w.chars().all(char::is_alphabetic) {
            continue;
        }
        if !has_common_pos_strict(analyzer, w) || is_vulgar_only(analyzer, w) {
            continue;
        }
        let skel = consonant_skeleton(w);
        if skel.len() < 3 || skel == ascii_katla(w) {
            continue;
        }
        let slot = skel_map.entry(skel).or_default();
        if slot.len() < MAX_SKELETON_TARGETS && !slot.iter().any(|(_, existing)| existing == w) {
            slot.push((acc.total, w.clone()));
        }
    }
    let mut ranked_skels: Vec<(u64, String, Vec<String>)> = skel_map
        .into_iter()
        .map(|(skel, mut targets)| {
            targets.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            targets.truncate(MAX_SKELETON_TARGETS);
            let top_c = targets.first().map_or(0, |t| t.0);
            let words: Vec<String> = targets.into_iter().map(|(_, w)| w).collect();
            (top_c, skel, words)
        })
        .collect();
    ranked_skels.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ranked_skels.truncate(cfg.max_skeletons);
    let consonant_skeletons: Vec<(String, Vec<String>)> = ranked_skels
        .into_iter()
        .map(|(_, skel, targets)| (skel, targets))
        .collect();

    // Build S6 frequency-validated split & merge tables (100% deterministic ordering before cap).
    let mut seed_split_map: BTreeMap<String, String> = BTreeMap::new();
    let validate_split = |fused: &str, target: &str| -> bool {
        if !target.contains(' ') || target == fused || fused.len() < 4 {
            return false;
        }
        if has_common_pos_strict(analyzer, fused) || has_verified_proper_strict(analyzer, fused) {
            return false;
        }
        let parts: Vec<&str> = target.split_whitespace().collect();
        if !(2..=3).contains(&parts.len()) {
            return false;
        }
        parts
            .iter()
            .all(|&p| has_common_pos_strict(analyzer, p) && !is_vulgar_only(analyzer, p))
    };

    for &(src, tgt) in SEED_TDK_SPLITS {
        if validate_split(src, tgt) {
            seed_split_map.insert(src.to_owned(), tgt.to_owned());
        }
    }

    // Mine additional S6 splits from frequent 2-word expressions in FineWeb-2 (excluding generic
    // `"bir"` so random `X+bir` pairs like `adambir` are never mined), collecting all qualifying
    // candidates and sorting deterministically by `(cnt desc, fused asc)` BEFORE capping at 600.
    let split_prone_words: HashSet<&str> = [
        "şey", "ki", "da", "de", "mi", "mı", "mu", "mü", "her", "hiç", "hiçbir", "ol", "olun",
        "olsun", "kal", "geldin", "geldiniz", "sonu", "içi", "arda", "peşe", "yana", "arada",
        "zaman", "kadar", "an", "anda", "ya", "çok", "tek", "etmek", "etti", "ettim", "etmez",
    ]
    .into_iter()
    .collect();
    let mut mined_split_candidates: Vec<(u32, String, String)> = Vec::new();
    for (&key, &cnt) in &bi_counts {
        if cnt < 400 {
            continue;
        }
        let p = (key >> 32) as usize;
        let c = (key & 0xFFFF_FFFF) as usize;
        if p == 0 || p >= id_to_word.len() || c >= id_to_word.len() {
            continue;
        }
        let w1 = &id_to_word[p];
        let w2 = &id_to_word[c];
        if !split_prone_words.contains(w1.as_str()) && !split_prone_words.contains(w2.as_str()) {
            continue;
        }
        if w1.chars().count() < 2 || w2.chars().count() < 2 {
            continue;
        }
        let fused = format!("{w1}{w2}");
        if seed_split_map.contains_key(&fused) {
            continue;
        }
        let fused_c = word_count_lookup.get(&fused).copied().unwrap_or(0);
        let target = format!("{w1} {w2}");
        if u64::from(cnt) >= 25 * fused_c.max(1) && validate_split(&fused, &target) {
            mined_split_candidates.push((cnt, fused, target));
        }
    }
    let split_map = select_deterministic_s6_splits(
        &seed_split_map,
        &mut mined_split_candidates,
        600,
        |f, t| validate_split(f, t),
    );

    // Build S6 merges (strictly TDK compounds validated against KKL2 + corpus ratio; expanded
    // suffix blacklist and `root_len >= split_c + 2` guard prevent false suffix merges like
    // `akşam+dan` or `ameli+yat`).
    let mut merge_map: BTreeMap<(String, String), String> = BTreeMap::new();
    for &(l, r, m) in SEED_TDK_MERGES {
        if has_common_pos_strict(analyzer, m) && !is_vulgar_only(analyzer, m) {
            merge_map.insert((l.to_owned(), r.to_owned()), m.to_owned());
        }
    }
    let clitic_blacklist: HashSet<&str> = [
        "de", "da", "ki", "mi", "mı", "mu", "mü", "la", "le", "ta", "te", "ne", "ve", "bu", "şu",
        "dan", "den", "tan", "ten", "nin", "nın", "nun", "nün", "ler", "lar", "lık", "lik", "luk",
        "lük", "sız", "siz", "suz", "süz", "cı", "ci", "cu", "cü", "çı", "çi", "çu", "çü", "ca",
        "ce", "ça", "çe", "yat", "sal", "sel", "sın", "sin", "sun", "sün", "dır", "dir", "dur",
        "dür", "tır", "tir", "tur", "tür", "mış", "miş", "muş", "müş", "yor", "ken",
    ]
    .into_iter()
    .collect();
    for (w, acc) in ranked_uni.iter().take(60_000) {
        if merge_map.len() >= 350 || acc.total < 200 || w.chars().count() < 6 {
            continue;
        }
        if !w.chars().all(char::is_alphabetic) || is_vulgar_only(analyzer, w) {
            continue;
        }
        let strict = analyzer.analyze_with_mode(w, AnalysisMode::Strict);
        let Some(root_len) = strict
            .iter()
            .filter(|a| {
                !analyzer.is_vulgar_analysis(a)
                    && !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation)
                    && a.morphemes.is_empty()
            })
            .map(|a| a.root.chars().count())
            .max()
        else {
            continue;
        };
        let char_offsets: Vec<usize> = w.char_indices().map(|(b, _)| b).collect();
        for (split_c, &b) in char_offsets
            .iter()
            .enumerate()
            .take(char_offsets.len().saturating_sub(2))
            .skip(3)
        {
            if root_len < split_c + 2 {
                continue;
            }
            let left = &w[..b];
            let right = &w[b..];
            if clitic_blacklist.contains(left) || clitic_blacklist.contains(right) {
                continue;
            }
            let (Some(&lid), Some(&rid)) = (word_to_id.get(left), word_to_id.get(right)) else {
                continue;
            };
            let bi_key = (u64::from(lid) << 32) | u64::from(rid);
            let sep_cnt = u64::from(bi_counts.get(&bi_key).copied().unwrap_or(0));
            if sep_cnt >= 2
                && acc.total >= 20 * sep_cnt
                && has_common_pos_strict(analyzer, left)
                && has_common_pos_strict(analyzer, right)
            {
                merge_map
                    .entry((left.to_owned(), right.to_owned()))
                    .or_insert_with(|| w.clone());
                break;
            }
        }
    }

    // Exclude non-ambiguous S6 miswritten-compound pairs from S1 bigrams so web-corpus
    // compound-splitting typos (e.g. `yardım sever`, PMI +3.82) never fight canonical S6 merges.
    let mut bigrams = bigrams;
    bigrams.retain(|b| {
        (b.prev == "bir" && b.curr == "takım")
            || !merge_map.contains_key(&(b.prev.clone(), b.curr.clone()))
    });

    let word_counts: Vec<(String, u64)> = ranked_uni
        .into_iter()
        .take(350_000)
        .map(|(w, a)| (w, a.total))
        .collect();

    let foreign_keep: Vec<String> = foreign_set.into_iter().collect();
    let brands: Vec<(String, String)> = brand_map.into_iter().collect();
    let splits: Vec<(String, String)> = split_map.into_iter().collect();
    let merges: Vec<(String, String, String)> =
        merge_map.into_iter().map(|((l, r), m)| (l, r, m)).collect();

    eprintln!(
        "[Stage 1] done in {:.2}s: S0={} uni=[{:.2},{:.2}] S1={} S3=({} foreign, {} brands) S5={} S6=({} splits, {} merges)",
        t0.elapsed().as_secs_f64(),
        unigrams.len(),
        uni_logp_min,
        uni_logp_max,
        bigrams.len(),
        foreign_keep.len(),
        brands.len(),
        consonant_skeletons.len(),
        splits.len(),
        merges.len()
    );

    Ok(Stage1Result {
        unigrams,
        uni_logp_min,
        uni_logp_max,
        bigrams,
        foreign_keep,
        brands,
        consonant_skeletons,
        splits,
        merges,
        total_tokens,
        total_lines,
        word_counts,
    })
}

// ============================================================================
// Section 4: Stage 2 — S2 Char-Harmony Averaged Perceptron
// ============================================================================

#[inline]
fn char_options_lower(orig: char) -> (usize, [char; 2]) {
    match orig {
        'c' => (2, ['c', 'ç']),
        'g' => (2, ['g', 'ğ']),
        'i' => (2, ['i', 'ı']),
        'o' => (2, ['o', 'ö']),
        's' => (2, ['s', 'ş']),
        'u' => (2, ['u', 'ü']),
        other => (1, [other, other]),
    }
}

fn viterbi_decode_s2(
    lower_in: &[char],
    first_vowel: usize,
    trans: &[f32; CHAR_TRANSITION_COUNT],
    weights: &HashMap<u64, f32>,
    feat_buf: &mut Vec<u64>,
) -> Vec<char> {
    let n = lower_in.len();
    if n == 0 {
        return Vec::new();
    }
    let mut dp = vec![[f32::NEG_INFINITY; CHAR_HARMONY_STATES]; n];
    let mut back_state = vec![[0u8; CHAR_HARMONY_STATES]; n];
    let mut back_char = vec![['\0'; CHAR_HARMONY_STATES]; n];

    let (opt0_n, opt0) = char_options_lower(lower_in[0]);
    let ambig0 = opt0_n > 1;
    for &cand in &opt0[..opt0_n] {
        let mut s = 0.0f32;
        if ambig0 {
            feat_buf.clear();
            extract_char_features(lower_in, 0, cand, feat_buf);
            for &h in feat_buf.iter() {
                s += weights.get(&h).copied().unwrap_or(0.0);
            }
        }
        let st = char_harmony_state(0, cand);
        if s > dp[0][st] {
            dp[0][st] = s;
            back_char[0][st] = cand;
        }
    }

    for pos in 1..n {
        let (opt_n, opts) = char_options_lower(lower_in[pos]);
        let ambig = opt_n > 1;
        let mut emit_s = [0.0f32; 2];
        if ambig {
            for (k, &cand) in opts[..opt_n].iter().enumerate() {
                feat_buf.clear();
                extract_char_features(lower_in, pos, cand, feat_buf);
                let mut s = 0.0f32;
                for &h in feat_buf.iter() {
                    s += weights.get(&h).copied().unwrap_or(0.0);
                }
                emit_s[k] = s;
            }
        }
        for prev_st in 0..CHAR_HARMONY_STATES {
            let prev_score = dp[pos - 1][prev_st];
            if !prev_score.is_finite() {
                continue;
            }
            for (k, &cand) in opts[..opt_n].iter().enumerate() {
                let next_st = char_harmony_state(prev_st, cand);
                let tr = if pos > first_vowel {
                    trans[prev_st * CHAR_HARMONY_STATES + next_st]
                } else {
                    0.0
                };
                let cand_score = prev_score + tr + emit_s[k];
                if cand_score > dp[pos][next_st] {
                    dp[pos][next_st] = cand_score;
                    back_state[pos][next_st] = prev_st as u8;
                    back_char[pos][next_st] = cand;
                }
            }
        }
    }

    let mut best_st = 0usize;
    let mut best_score = f32::NEG_INFINITY;
    for (st, &score) in dp[n - 1].iter().enumerate() {
        if score > best_score {
            best_score = score;
            best_st = st;
        }
    }
    let mut out = vec!['\0'; n];
    let mut st = best_st;
    for pos in (0..n).rev() {
        out[pos] = back_char[pos][st];
        st = back_state[pos][st] as usize;
    }
    out
}

fn train_s2_char_harmony(
    cfg: &TrainConfig,
    word_counts: &[(String, u64)],
    foreign_keep: &[String],
) -> ([f32; CHAR_TRANSITION_COUNT], Vec<(u64, f32)>) {
    let t0 = Instant::now();
    let foreign_set: HashSet<&str> = foreign_keep.iter().map(String::as_str).collect();
    let mut rng = Rng64::new(cfg.seed ^ 0x52_2026);

    // Keep ONLY the dominant surface per `ascii_katla` group (`count * 100 >= group_total * 60`)
    // so contradictory ASCII web twins (`turkiye` vs `türkiye`, `cok` vs `çok`) never cancel out
    // OOV char-harmony diacritic weights!
    let mut ascii_group_totals: HashMap<String, u64> = HashMap::with_capacity(word_counts.len());
    for (w, cnt) in word_counts {
        *ascii_group_totals.entry(ascii_katla(w)).or_insert(0) += *cnt;
    }

    // Collect balanced vocabulary of dominant diacritic-bearing and clean ASCII Turkish words.
    let mut train_words: Vec<(Vec<char>, Vec<char>, usize)> = Vec::new();
    for (w, cnt) in word_counts {
        if train_words.len() >= cfg.s2_words {
            break;
        }
        if *cnt < 2 || foreign_set.contains(w.as_str()) {
            continue;
        }
        let grp_tot = ascii_group_totals
            .get(&ascii_katla(w))
            .copied()
            .unwrap_or(*cnt);
        if (*cnt).saturating_mul(100) < grp_tot.saturating_mul(60) {
            continue;
        }
        let gold_chars: Vec<char> = w.chars().collect();
        if !(3..=28).contains(&gold_chars.len())
            || !gold_chars.iter().all(|c| c.is_alphabetic())
            || gold_chars
                .iter()
                .any(|&c| matches!(c, 'q' | 'w' | 'x' | 'â' | 'î' | 'û'))
        {
            continue;
        }
        let folded: String = fold_diacritics_keep_case(w);
        let lower_in: Vec<char> = folded.chars().map(feature_lower_char).collect();
        if lower_in.len() != gold_chars.len()
            || !lower_in.iter().any(|&c| is_ascii_ambiguous_char(c))
        {
            continue;
        }
        let fv = first_vowel_position(&lower_in);
        train_words.push((lower_in, gold_chars, fv));
    }

    let mut trans = [0.0f32; CHAR_TRANSITION_COUNT];
    let mut trans_acc = [0.0f64; CHAR_TRANSITION_COUNT];
    let mut w_cur: HashMap<u64, f32> = HashMap::with_capacity(200_000);
    let mut w_acc: HashMap<u64, (f64, u64)> = HashMap::with_capacity(200_000);
    let mut step = 0u64;
    let mut feat_buf: Vec<u64> = Vec::with_capacity(32);

    let mut order: Vec<usize> = (0..train_words.len()).collect();
    for epoch in 0..cfg.s2_epochs {
        rng.shuffle(&mut order);
        let mut errors = 0usize;
        for &idx in &order {
            step += 1;
            let (ref lower_in, ref gold_chars, fv) = train_words[idx];
            let pred = viterbi_decode_s2(lower_in, fv, &trans, &w_cur, &mut feat_buf);
            if pred != *gold_chars {
                errors += 1;
                let mut g_st = 0usize;
                let mut p_st = 0usize;
                for pos in 0..lower_in.len() {
                    let g_next = char_harmony_state(g_st, gold_chars[pos]);
                    let p_next = char_harmony_state(p_st, pred[pos]);
                    if pos > fv && (g_st != p_st || g_next != p_next) {
                        let gi = g_st * CHAR_HARMONY_STATES + g_next;
                        let pi = p_st * CHAR_HARMONY_STATES + p_next;
                        trans[gi] += 1.0;
                        trans[pi] -= 1.0;
                        let s_prev = (step - 1) as f64;
                        trans_acc[gi] += s_prev;
                        trans_acc[pi] -= s_prev;
                    }
                    if is_ascii_ambiguous_char(lower_in[pos]) && gold_chars[pos] != pred[pos] {
                        feat_buf.clear();
                        extract_char_features(lower_in, pos, gold_chars[pos], &mut feat_buf);
                        for &h in &feat_buf {
                            let cur = w_cur.entry(h).or_insert(0.0);
                            let (sum, last) = w_acc.entry(h).or_insert((0.0, 0));
                            *sum += f64::from(*cur) * ((step - *last) as f64);
                            *last = step;
                            *cur += 1.0;
                        }
                        feat_buf.clear();
                        extract_char_features(lower_in, pos, pred[pos], &mut feat_buf);
                        for &h in &feat_buf {
                            let cur = w_cur.entry(h).or_insert(0.0);
                            let (sum, last) = w_acc.entry(h).or_insert((0.0, 0));
                            *sum += f64::from(*cur) * ((step - *last) as f64);
                            *last = step;
                            *cur -= 1.0;
                        }
                    }
                    g_st = g_next;
                    p_st = p_next;
                }
            }
        }
        let acc = 100.0 * (1.0 - (errors as f64) / (train_words.len().max(1) as f64));
        eprintln!(
            "[Stage 2 S2] epoch {}/{}: words={} train_word_acc={:.2}% active_feats={}",
            epoch + 1,
            cfg.s2_epochs,
            train_words.len(),
            acc,
            w_cur.len()
        );
    }

    let denom = (step.max(1)) as f64;
    let mut avg_trans = [0.0f32; CHAR_TRANSITION_COUNT];
    for i in 0..CHAR_TRANSITION_COUNT {
        // trans_acc stored sum of (delta * step); averaged weight = w_final - trans_acc / step.
        let avg = f64::from(trans[i]) - trans_acc[i] / denom;
        avg_trans[i] = avg as f32;
    }

    let mut avg_weights: Vec<(u64, f32)> = w_cur
        .into_iter()
        .filter_map(|(h, cur)| {
            let (mut sum, last) = w_acc.get(&h).copied().unwrap_or((0.0, 0));
            sum += f64::from(cur) * ((step - last) as f64);
            let avg = (sum / denom) as f32;
            (avg.is_finite() && avg.abs() >= 1e-4).then_some((h, avg))
        })
        .collect();
    avg_weights
        .sort_unstable_by(|a, b| b.1.abs().total_cmp(&a.1.abs()).then_with(|| a.0.cmp(&b.0)));
    avg_weights.truncate(cfg.max_char_weights);
    avg_weights.sort_unstable_by_key(|&(h, _)| h);

    eprintln!(
        "[Stage 2 S2] finished in {:.2}s: kept {} char weights",
        t0.elapsed().as_secs_f64(),
        avg_weights.len()
    );
    (avg_trans, avg_weights)
}

// ============================================================================
// Section 5: Stage 3 — S4 Deasciifier Structured MIRA/Averaged Perceptron
// ============================================================================

struct CachedDeascSent {
    tokens: Vec<String>,
    lower_inputs: Vec<String>,
    sent_has_diacritics: bool,
    all_cands: Vec<Vec<DeascCandidate>>,
    gold_idx: Vec<usize>,
    is_clean_sent: bool,
}

#[derive(Clone, Copy)]
struct DeascBeamHyp {
    score: f32,
    prev2: u16,
    prev1: u16,
    backptr: u16,
}

fn decode_deasc_beam8(
    model: &NormalizationModel,
    sent: &CachedDeascSent,
    w_dense: &[f32; DEASC_DENSE_DIM],
    w_sparse: &HashMap<u64, f32>,
    feat_buf: &mut Vec<u64>,
) -> Vec<usize> {
    let n = sent.tokens.len();
    if n == 0 {
        return Vec::new();
    }
    let score_cand = |i: usize,
                      prev2: &str,
                      prev1: &str,
                      next1: &str,
                      cand: &DeascCandidate,
                      fb: &mut Vec<u64>|
     -> f32 {
        let dense = extract_deasc_dense_features(
            model,
            &sent.tokens[i],
            prev2,
            prev1,
            next1,
            cand,
            sent.sent_has_diacritics,
        );
        let mut s = 0.0f32;
        for k in 0..DEASC_DENSE_DIM {
            s += w_dense[k] * dense[k];
        }
        fb.clear();
        extract_deasc_sparse_features(&sent.tokens[i], prev2, prev1, next1, cand, fb);
        for &h in fb.iter() {
            s += w_sparse.get(&h).copied().unwrap_or(0.0);
        }
        s
    };

    let mut lattice: Vec<Vec<DeascBeamHyp>> = Vec::with_capacity(n);
    let next0 = sent.lower_inputs.get(1).map_or("", String::as_str);
    let mut beam0: Vec<DeascBeamHyp> = sent.all_cands[0]
        .iter()
        .enumerate()
        .map(|(c_idx, cand)| DeascBeamHyp {
            score: score_cand(0, "", "", next0, cand, feat_buf),
            prev2: u16::MAX,
            prev1: c_idx as u16,
            backptr: 0,
        })
        .collect();
    beam0.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.prev1.cmp(&b.prev1))
            .then_with(|| a.prev2.cmp(&b.prev2))
    });
    beam0.truncate(8);
    lattice.push(beam0);

    for i in 1..n {
        let next1 = sent.lower_inputs.get(i + 1).map_or("", String::as_str);
        let prev_beam = &lattice[i - 1];
        let mut next_beam: Vec<DeascBeamHyp> =
            Vec::with_capacity(prev_beam.len().saturating_mul(sent.all_cands[i].len()));
        for (b_idx, hyp) in prev_beam.iter().enumerate() {
            let p2 = if i >= 2 && hyp.prev2 != u16::MAX {
                sent.all_cands[i - 2]
                    .get(hyp.prev2 as usize)
                    .map_or("", |c| c.lower.as_str())
            } else {
                ""
            };
            let p1 = sent.all_cands[i - 1]
                .get(hyp.prev1 as usize)
                .map_or("", |c| c.lower.as_str());
            for (c_idx, cand) in sent.all_cands[i].iter().enumerate() {
                let total = hyp.score + score_cand(i, p2, p1, next1, cand, feat_buf);
                let sp2 = hyp.prev1;
                let sp1 = c_idx as u16;
                if let Some(ex) = next_beam
                    .iter_mut()
                    .find(|e| e.prev2 == sp2 && e.prev1 == sp1)
                {
                    if total > ex.score {
                        ex.score = total;
                        ex.backptr = b_idx as u16;
                    }
                } else {
                    next_beam.push(DeascBeamHyp {
                        score: total,
                        prev2: sp2,
                        prev1: sp1,
                        backptr: b_idx as u16,
                    });
                }
            }
        }
        next_beam.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.prev1.cmp(&b.prev1))
                .then_with(|| a.prev2.cmp(&b.prev2))
        });
        next_beam.truncate(8);
        lattice.push(next_beam);
    }

    let mut chosen = vec![0usize; n];
    let mut bpos = 0usize;
    for i in (0..n).rev() {
        if let Some(hyp) = lattice[i].get(bpos) {
            chosen[i] = hyp.prev1 as usize;
            bpos = hyp.backptr as usize;
        }
    }
    chosen
}

fn collect_path_deasc_features(
    model: &NormalizationModel,
    sent: &CachedDeascSent,
    path: &[usize],
    dense_out: &mut [f64; DEASC_DENSE_DIM],
    sparse_out: &mut BTreeMap<u64, f64>,
    sign: f64,
    feat_buf: &mut Vec<u64>,
) {
    for i in 0..sent.tokens.len() {
        let p2 = if i >= 2 {
            sent.all_cands[i - 2][path[i - 2]].lower.as_str()
        } else {
            ""
        };
        let p1 = if i >= 1 {
            sent.all_cands[i - 1][path[i - 1]].lower.as_str()
        } else {
            ""
        };
        let n1 = sent.lower_inputs.get(i + 1).map_or("", String::as_str);
        let cand = &sent.all_cands[i][path[i]];
        let d = extract_deasc_dense_features(
            model,
            &sent.tokens[i],
            p2,
            p1,
            n1,
            cand,
            sent.sent_has_diacritics,
        );
        for k in 0..DEASC_DENSE_DIM {
            dense_out[k] += sign * f64::from(d[k]);
        }
        feat_buf.clear();
        extract_deasc_sparse_features(&sent.tokens[i], p2, p1, n1, cand, feat_buf);
        for &h in feat_buf.iter() {
            *sparse_out.entry(h).or_insert(0.0) += sign;
        }
    }
}

#[inline]
fn has_foreign_ortho_cue_word(lower_ascii: &str) -> bool {
    if lower_ascii.bytes().any(|b| matches!(b, b'q' | b'w' | b'x')) {
        return true;
    }
    const PATS: &[&str] = &[
        "sh", "ch", "th", "ph", "ck", "gh", "wh", "qu", "oo", "ee", "tion", "ment", "ness", "ing",
        "able", "ible", "ious",
    ];
    PATS.iter().any(|p| lower_ascii.contains(p))
}

/// Returns `true` when an unanalyzed (outside `Strict` Turkish and outside `S3`) token is a clean
/// OOV Turkish/foreign/proper gold word safe to retain in `S4` (`S2` OOV harmony training) and
/// `S7` (OOV identity-boundary calibration) training sentences.
fn is_clean_oov_gold_token(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    rw: &str,
    allow_diac_oov: bool,
    allow_ascii_oov: bool,
) -> bool {
    let char_len = rw.chars().count();
    if !(3..=24).contains(&char_len) || is_vulgar_only(analyzer, rw) {
        return false;
    }
    let alpha_or_single_apos = if let Some((stem, tail)) = split_apostrophe(rw) {
        !stem.is_empty()
            && !tail.is_empty()
            && stem.chars().all(char::is_alphabetic)
            && tail.chars().all(char::is_alphabetic)
    } else {
        rw.chars().all(char::is_alphabetic)
    };
    if !alpha_or_single_apos {
        return false;
    }

    // Reject ANY OOV token (both ASCII-folded like `guzel` AND partially-diacriticized typos like
    // `geçmis`, `olmadıgı`, `boşlugundan`, `tanıgı`, `Bıcaklı`, `çikarmaya`) that has a clean
    // `Flexible` Turkish morphological parse! Only genuine unparseable OOV words (true Turkish
    // neologisms/slang for S2 harmony, or foreign/proper loanwords for S7 OOV-identity calibration)
    // should ever be admitted as clean OOV gold!
    if rw.chars().any(is_ascii_ambiguous_char) {
        let flex = analyzer.analyze_with_mode(rw, AnalysisMode::Flexible);
        let has_clean_flex_parse = flex.iter().any(|a| {
            if analyzer.is_vulgar_analysis(a) || a.pos == Pos::Abbreviation {
                return false;
            }
            a.pos != Pos::ProperNoun
                || analyzer
                    .proper_headword(&a.root)
                    .is_some_and(|h| h.verified)
        });
        if has_clean_flex_parse {
            return false;
        }
    }

    let lo = lm_lower_token(rw);
    if has_turkish_diacritic(rw) {
        return allow_diac_oov && rw.chars().all(char::is_alphabetic) && !is_mixed_case(rw);
    }
    if !allow_ascii_oov {
        return false;
    }
    // Accept clean TitleCase / apostrophized foreign proper names, short ALL-CAPS acronyms,
    // foreign-shaped loanwords, or corpus-attested clean ASCII OOV tokens.
    let is_title_or_apos_proper = is_title_case(rw)
        || split_apostrophe(rw).is_some_and(|(stem, _)| is_title_case(stem))
        || (char_len <= 6 && is_all_uppercase(rw) && rw.is_ascii());
    if is_title_or_apos_proper {
        return true;
    }
    let ascii = ascii_katla(rw);
    has_foreign_ortho_cue_word(&ascii) || model.unigram(&lo).is_some()
}

/// Verifies that a candidate clean Turkish training segment has explicit Turkish diacritics AND
/// that every lexical token is clean `Strict`-valid Turkish (common POS or capitalized proper
/// noun/brand/foreign-keep), optionally retaining up to `max_clean_oov` clean unprotected OOV
/// tokens so `S4` trains `S2` OOV harmony (`w[16]`/`w[17]`) and `S7` calibrates OOV identity vs
/// 1-edit rewrites without inflating `w[9..11]`.
fn is_clean_turkish_gold_words_with_oov(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    words: &[&str],
    max_clean_oov: usize,
) -> bool {
    is_clean_turkish_gold_words_with_oov_opts(analyzer, model, words, max_clean_oov, true, true)
}

fn is_clean_turkish_gold_words_with_oov_opts(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    words: &[&str],
    max_clean_oov: usize,
    allow_diac_oov: bool,
    allow_ascii_oov: bool,
) -> bool {
    if words.len() < 3 || !words.iter().any(|w| has_turkish_diacritic(w)) {
        return false;
    }
    let mut oov_used = 0usize;
    for (wi, &rw) in words.iter().enumerate() {
        let lo = lm_lower_token(rw);
        if model.lookup_split(&lo).is_some() {
            return false;
        }
        if let Some(cb) = model.canonical_brand(&lo)
            && cb != rw
        {
            return false;
        }
        if analyzer
            .informal_rewrites(rw)
            .iter()
            .any(|r| !r.soft_homograph)
        {
            return false;
        }
        if wi + 1 < words.len()
            && model
                .lookup_merge(&lo, &lm_lower_token(words[wi + 1]))
                .is_some()
        {
            return false;
        }
        let ascii = ascii_katla(rw);
        let is_foreign_or_brand = model.is_foreign_keep(&ascii)
            || model.canonical_brand(&lo).is_some()
            || (ascii != lo && model.canonical_brand(&ascii).is_some())
            || split_apostrophe(rw).is_some_and(|(stem, _)| {
                let st_lo = lm_lower_token(stem);
                let st_ascii = ascii_katla(stem);
                model.is_foreign_keep(&st_ascii)
                    || model.canonical_brand(&st_lo).is_some()
                    || (st_ascii != st_lo && model.canonical_brand(&st_ascii).is_some())
            });
        if is_foreign_or_brand {
            continue;
        }
        let starts_upper = rw.chars().next().is_some_and(char::is_uppercase);
        let strict = analyzer.analyze_with_mode(rw, AnalysisMode::Strict);
        let ok_strict = strict.iter().any(|a| {
            if analyzer.is_vulgar_analysis(a) {
                return false;
            }
            if !matches!(a.pos, Pos::ProperNoun | Pos::Abbreviation) {
                return true;
            }
            if a.pos == Pos::Abbreviation {
                return starts_upper;
            }
            // ProperNoun: MUST be capitalized AND if inflected (morphemes non-empty), must either
            // carry an apostrophe or be a TDK no-quote proper noun / derivational form!
            if !starts_upper {
                return false;
            }
            if a.morphemes.is_empty() || rw.contains('\'') {
                return true;
            }
            analyzer
                .proper_headword(&a.root)
                .is_some_and(|h| h.no_quote)
        });
        if !ok_strict {
            // Only admit genuinely unanalyzed clean OOV tokens (not lowercase ProperNoun failures).
            let only_failed_casing = strict
                .iter()
                .any(|a| !analyzer.is_vulgar_analysis(a) && a.pos == Pos::ProperNoun);
            if !only_failed_casing
                && oov_used < max_clean_oov
                && is_clean_oov_gold_token(analyzer, model, rw, allow_diac_oov, allow_ascii_oov)
            {
                oov_used += 1;
                continue;
            }
            return false;
        }
    }
    true
}

fn sample_clean_sentences(
    train_path: &Path,
    trmor_train: &[String],
    target_count: usize,
    seed: u64,
) -> Result<Vec<String>, String> {
    reject_forbidden_corpus_path(train_path)?;
    let mut rng = Rng64::new(seed);
    let mut reservoir: Vec<String> = Vec::with_capacity(target_count);
    let mut seen = 0usize;

    let mut consider = |line: &str| {
        let wcnt = line.split_whitespace().count();
        if !(4..=28).contains(&wcnt) || line.len() > 260 || !has_turkish_diacritic(line) {
            return;
        }
        seen += 1;
        if reservoir.len() < target_count {
            reservoir.push(normalize_curly_apostrophes(line).into_owned());
        } else {
            let j = rng.range(seen);
            if j < target_count {
                reservoir[j] = normalize_curly_apostrophes(line).into_owned();
            }
        }
    };

    // Include a bounded fraction of clean formal TrMor2018 train sentences (b%10<8).
    for s in trmor_train.iter().take(target_count / 6) {
        consider(s);
    }

    let f =
        File::open(train_path).map_err(|e| format!("cannot open {}: {e}", train_path.display()))?;
    let reader = BufReader::with_capacity(256 * 1024, f);
    // Cap scan at 3.5M lines for fast deterministic sampling of clean diacritic-bearing lines.
    for (idx, line_res) in reader.lines().enumerate() {
        if idx >= 3_500_000 {
            break;
        }
        let line = line_res.map_err(|e| format!("read error: {e}"))?;
        consider(&line);
    }
    Ok(reservoir)
}

fn build_deasc_cache_example(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    clean_sent: &str,
    seed: u64,
) -> Option<CachedDeascSent> {
    let mut rng = Rng64::new(seed);
    let norm_clean = normalize_curly_apostrophes(clean_sent);
    let mut segs: Vec<Vec<&str>> = Vec::new();
    line_word_segments(&norm_clean, &mut segs);
    let seg = segs.into_iter().max_by_key(Vec::len)?;
    // Admit clean diacritic-bearing Turkish OOVs on all sentences (for positive `S2` OOV harmony
    // calibration) while sampling unprotected ASCII OOV sentences at 12% so `S2` is NOT drowned by
    // 95% ASCII foreign-OOV identity examples.
    let allow_ascii_oov = rng.next_f64() < 0.12;
    if !(3..=24).contains(&seg.len())
        || !is_clean_turkish_gold_words_with_oov_opts(
            analyzer,
            model,
            &seg,
            2,
            true,
            allow_ascii_oov,
        )
    {
        return None;
    }

    // Balanced multi-regime diacritic noise:
    // - 25% Clean untouched Turkish (`0%`)
    // - 27% Full ASCII fold (`100%`, incl. lowercase social variant)
    // - 20% 50% mixed fold + intra-word partial drops
    // - 16% 25% light mixed fold + intra-word partial drops
    // - 12% Dedicated intra-word partial diacritic drops (`çalışıyorum -> çalisiyorum`)
    let roll = rng.next_f64();
    let is_clean_sent = roll < 0.25;
    let full_fold = !is_clean_sent && roll < 0.52;
    let lower_fold = full_fold && rng.next_f64() < 0.30;
    let mixed_50 = !is_clean_sent && !full_fold && roll < 0.72;
    let mixed_25 = !is_clean_sent && !full_fold && !mixed_50 && roll < 0.88;
    let partial_only = !is_clean_sent && !full_fold && !mixed_50 && !mixed_25;

    let mut noisy_toks: Vec<String> = Vec::with_capacity(seg.len());
    let mut gold_toks: Vec<String> = Vec::with_capacity(seg.len());

    for &w in &seg {
        let mut g = w.to_owned();
        if lower_fold {
            g = kucult(w);
        }
        let n = if is_clean_sent {
            g.clone()
        } else if full_fold {
            fold_diacritics_keep_case(&g)
        } else if partial_only {
            fold_partial_diacritics_word(&g, &mut rng).unwrap_or_else(|| {
                if rng.next_f64() < 0.35 {
                    fold_diacritics_keep_case(&g)
                } else {
                    g.clone()
                }
            })
        } else {
            let p = if mixed_50 {
                0.50
            } else if mixed_25 {
                0.25
            } else {
                0.50
            };
            if rng.next_f64() < p {
                if rng.next_f64() < 0.35 {
                    fold_partial_diacritics_word(&g, &mut rng)
                        .unwrap_or_else(|| fold_diacritics_keep_case(&g))
                } else {
                    fold_diacritics_keep_case(&g)
                }
            } else {
                g.clone()
            }
        };
        noisy_toks.push(n);
        gold_toks.push(g);
    }

    let opts = DeasciifyOptions::default();
    let all_cands: Vec<Vec<DeascCandidate>> = noisy_toks
        .iter()
        .map(|t| generate_deasc_candidates(analyzer, model, t, &opts))
        .collect();
    if all_cands.iter().all(|c| c.len() <= 1) {
        return None;
    }

    let mut gold_idx = Vec::with_capacity(noisy_toks.len());
    for (cands, g) in all_cands.iter().zip(gold_toks.iter()) {
        let found = cands.iter().position(|c| c.surface == *g).or_else(|| {
            let g_nc = strip_circumflex(g);
            cands
                .iter()
                .position(|c| strip_circumflex(&c.surface) == g_nc)
        });
        gold_idx.push(found?);
    }

    let sent_has_diacritics = noisy_toks.iter().any(|t| has_turkish_diacritic(t));
    let lower_inputs: Vec<String> = noisy_toks.iter().map(|t| lm_lower_token(t)).collect();
    Some(CachedDeascSent {
        tokens: noisy_toks,
        lower_inputs,
        sent_has_diacritics,
        all_cands,
        gold_idx,
        is_clean_sent,
    })
}

type PerceptronWeights = (Vec<f32>, Vec<(u64, f32)>);

fn train_s4_deasciifier(
    cfg: &TrainConfig,
    analyzer: &Analyzer,
    stage2_model: &NormalizationModel,
    clean_sents: &[String],
) -> Result<PerceptronWeights, String> {
    let t0 = Instant::now();
    let n_threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
        .clamp(1, 8);
    let chunk_size = clean_sents.len().div_ceil(n_threads).max(1);

    // Build candidate caches in parallel while preserving exact deterministic index order!
    let mut cached: Vec<CachedDeascSent> = Vec::with_capacity(clean_sents.len());
    std::thread::scope(|scope| -> Result<(), String> {
        let mut handles = Vec::new();
        for (chunk_idx, chunk) in clean_sents.chunks(chunk_size).enumerate() {
            let base = chunk_idx * chunk_size;
            let seed_base = cfg.seed ^ 0x54_2026;
            handles.push(scope.spawn(move || {
                let mut local = Vec::with_capacity(chunk.len());
                for (offset, s) in chunk.iter().enumerate() {
                    let s_seed = seed_base.wrapping_add((base + offset) as u64 * 0x9E37_79B9);
                    if let Some(ex) = build_deasc_cache_example(analyzer, stage2_model, s, s_seed) {
                        local.push(ex);
                    }
                }
                local
            }));
        }
        for h in handles {
            let part = h
                .join()
                .map_err(|_| "Stage 3 S4 cache worker thread panicked".to_owned())?;
            cached.extend(part);
        }
        Ok(())
    })?;

    let s2_oov_sents = cached
        .iter()
        .filter(|s| {
            s.all_cands
                .iter()
                .any(|cs| cs.iter().any(|c| c.is_oov_harmony))
        })
        .count();
    eprintln!(
        "[Stage 3 S4] cached {} clean-gold deasc training sentences ({} with active S2 OOV candidates) in {:.2}s",
        cached.len(),
        s2_oov_sents,
        t0.elapsed().as_secs_f64()
    );

    // Two-phase co-calibrated structured MIRA/averaged perceptron for S4:
    // - Epoch 0 (dense-only warmup when `s4_epochs >= 2`): calibrates all 23 dense weights
    //   (`S0`, `S0(root)`, `S1`, `S2` OOV harmony, `secim.kkm1`, `clean_iv`) without sparse
    //   starvation, then snapshots `w_dense_warmup` and resets averaging counters.
    // - Epochs 1..s4_epochs (joint dense + residual sparse): enables sparse updates with gentle
    //   step (`0.35 * alpha`) and proximal L2 anchoring toward `w_dense_warmup`, enforcing only
    //   true linguistic sign/range invariants (notably `w[15] >= 0.0`) with zero floor pinning.
    let mut w_dense = INIT_DEASC_DENSE;
    let mut w_dense_anchor = INIT_DEASC_DENSE;
    let mut d_acc = [0.0f64; DEASC_DENSE_DIM];
    let mut w_sparse: HashMap<u64, f32> = HashMap::with_capacity(400_000);
    let mut s_acc: HashMap<u64, (f64, u64)> = HashMap::with_capacity(400_000);
    let mut upd_cnt: HashMap<u64, u32> = HashMap::with_capacity(400_000);
    let mut step = 0u64;
    let mut rng = Rng64::new(cfg.seed ^ 0x54_9999);
    let mut feat_buf: Vec<u64> = Vec::with_capacity(32);

    let mira_c = cfg.mira_c_s4;
    let mut order: Vec<usize> = (0..cached.len()).collect();
    for epoch in 0..cfg.s4_epochs {
        let warmup_dense_only = cfg.s4_epochs >= 2 && epoch == 0;
        let l2_anchor = if warmup_dense_only { 0.04f64 } else { 0.08f64 };
        rng.shuffle(&mut order);
        let mut tok_total = 0usize;
        let mut tok_err = 0usize;
        let mut updates = 0usize;

        for &idx in &order {
            step += 1;
            let sent = &cached[idx];
            let pred = decode_deasc_beam8(stage2_model, sent, &w_dense, &w_sparse, &mut feat_buf);
            tok_total += sent.tokens.len();

            let mut errs = 0usize;
            let mut weighted_loss = 0.0f64;
            for (i, (&p_idx, &g_idx)) in pred.iter().zip(sent.gold_idx.iter()).enumerate() {
                if p_idx != g_idx {
                    errs += 1;
                    let gold_is_id = sent.all_cands[i][g_idx].is_identity;
                    weighted_loss += if sent.is_clean_sent || gold_is_id {
                        3.6
                    } else {
                        2.6
                    };
                }
            }
            if errs == 0 {
                continue;
            }
            tok_err += errs;
            updates += 1;

            let mut diff_dense = [0.0f64; DEASC_DENSE_DIM];
            let mut diff_sparse: BTreeMap<u64, f64> = BTreeMap::new();
            collect_path_deasc_features(
                stage2_model,
                sent,
                &sent.gold_idx,
                &mut diff_dense,
                &mut diff_sparse,
                1.0,
                &mut feat_buf,
            );
            collect_path_deasc_features(
                stage2_model,
                sent,
                &pred,
                &mut diff_dense,
                &mut diff_sparse,
                -1.0,
                &mut feat_buf,
            );

            let mut dot_wd = 0.0f64;
            let mut norm_sq = 0.0f64;
            for k in 0..DEASC_DENSE_DIM {
                dot_wd += f64::from(w_dense[k]) * diff_dense[k];
                norm_sq += diff_dense[k] * diff_dense[k];
            }
            if !warmup_dense_only {
                for (&h, &v) in &diff_sparse {
                    if v.abs() < 1e-9 {
                        continue;
                    }
                    let cur = f64::from(w_sparse.get(&h).copied().unwrap_or(0.0));
                    dot_wd += cur * v;
                    norm_sq += v * v;
                }
            }
            if norm_sq <= 1e-9 {
                continue;
            }
            let margin_viol = (weighted_loss - dot_wd).max(0.0);
            let alpha = (margin_viol / norm_sq).clamp(0.0, mira_c);
            if alpha <= 1e-9 {
                continue;
            }

            let alpha_d = if warmup_dense_only {
                alpha * 0.25
            } else {
                alpha * 0.12
            };
            let s_prev = (step - 1) as f64;
            for k in 0..DEASC_DENSE_DIM {
                let old = w_dense[k];
                let reg = l2_anchor * f64::from(old - w_dense_anchor[k]);
                let delta = alpha_d * (diff_dense[k] - reg);
                let mut next = old + delta as f32;
                // True linguistic sign/range invariants (preventing collapse to 0.00 or sign flips):
                next = match k {
                    0 => next.clamp(0.80, 6.0),    // uni_norm
                    1 => next.clamp(0.0, 3.0),     // uni_present
                    2 => next.clamp(0.20, 3.0),    // bi_prev1
                    3 => next.clamp(0.0, 1.5),     // bi_prev2
                    4 => next.clamp(0.0, 1.5),     // bi_next1
                    6 => next.clamp(0.80, 4.5),    // preserves_tr_diacritics
                    7 => next.clamp(0.35, 2.5),    // clean_iv_exact
                    8 => next.clamp(0.0, 1.5),     // clean_iv_exact in diac sent
                    9 => next.clamp(-0.80, 0.0),   // edit_count
                    10 => next.clamp(0.40, 4.5),   // is_morph_valid
                    11 => next.clamp(0.20, 3.0),   // is_strict_valid
                    12 => next.clamp(0.20, 2.5),   // has_common_pos
                    13 => next.clamp(0.0, 2.5),    // proper_match
                    14 => next.clamp(0.0, 1.5),    // min_morph_feat
                    15 => next.clamp(0.0, 1.5),    // ln(1 + analysis_count): NEVER negative!
                    16 => next.clamp(0.15, 3.0),   // char_harmony_score
                    17 => next.clamp(-3.0, -0.35), // is_oov_harmony
                    20 => next.clamp(0.0, 3.0),    // root_uni_norm
                    21 => next.clamp(0.0, 3.5),    // oov_surface_root_uni_norm
                    22 => next.clamp(0.45, 3.5),   // is_secim_preferred
                    _ => next,
                };
                let actual = f64::from(next - old);
                w_dense[k] = next;
                d_acc[k] += actual * s_prev;
            }
            if !warmup_dense_only {
                let alpha_s = alpha * 0.22;
                for (h, v) in diff_sparse {
                    if v.abs() < 1e-9 {
                        continue;
                    }
                    let delta = (alpha_s * v) as f32;
                    let cur = w_sparse.entry(h).or_insert(0.0);
                    let (sum, last) = s_acc.entry(h).or_insert((0.0, 0));
                    *sum += f64::from(*cur) * ((step - *last) as f64);
                    *last = step;
                    *cur = (*cur + delta).clamp(-1.25, 1.25);
                    let cnt = upd_cnt.entry(h).or_insert(0);
                    *cnt = cnt.saturating_add(1);
                }
            }
        }
        let acc = 100.0 * (1.0 - (tok_err as f64) / (tok_total.max(1) as f64));
        eprintln!(
            "[Stage 3 S4] epoch {}/{}{}: tok_acc={:.2}% updates={} active_sparse={}",
            epoch + 1,
            cfg.s4_epochs,
            if warmup_dense_only {
                " (dense-warmup)"
            } else {
                ""
            },
            acc,
            updates,
            w_sparse.len()
        );
        if warmup_dense_only {
            eprintln!(
                "[Stage 3 S4] post-warmup dense: {:?}",
                w_dense
                    .iter()
                    .map(|x| (x * 1000.0).round() / 1000.0)
                    .collect::<Vec<_>>()
            );
            w_dense_anchor = w_dense;
            d_acc = [0.0f64; DEASC_DENSE_DIM];
            step = 0;
        }
    }

    let denom = (step.max(1)) as f64;
    let mut avg_dense = vec![0.0f32; DEASC_DENSE_DIM];
    for k in 0..DEASC_DENSE_DIM {
        avg_dense[k] = (f64::from(w_dense[k]) - d_acc[k] / denom) as f32;
    }
    eprintln!(
        "[Stage 3 S4] learned dense: {:?}",
        avg_dense
            .iter()
            .map(|x| (x * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>()
    );

    let min_upd = if cached.len() >= 80_000 { 2u32 } else { 1u32 };
    let mut avg_sparse: Vec<(u64, f32)> = w_sparse
        .into_iter()
        .filter_map(|(h, cur)| {
            if upd_cnt.get(&h).copied().unwrap_or(0) < min_upd {
                return None;
            }
            let (mut sum, last) = s_acc.get(&h).copied().unwrap_or((0.0, 0));
            sum += f64::from(cur) * ((step - last) as f64);
            let avg = (sum / denom) as f32;
            (avg.is_finite() && avg.abs() >= 1e-4).then_some((h, avg))
        })
        .collect();
    avg_sparse.sort_unstable_by(|a, b| b.1.abs().total_cmp(&a.1.abs()).then_with(|| a.0.cmp(&b.0)));
    avg_sparse.truncate(cfg.max_deasc_sparse);
    avg_sparse.sort_unstable_by_key(|&(h, _)| h);

    eprintln!(
        "[Stage 3 S4] finished in {:.2}s: kept {} sparse weights (min_upd={})",
        t0.elapsed().as_secs_f64(),
        avg_sparse.len(),
        min_upd
    );
    Ok((avg_dense, avg_sparse))
}

// ============================================================================
// Section 6: Stage 4 — S7 Semi-Markov Span Normalizer Structured MIRA Perceptron
// ============================================================================

struct CachedNormSent {
    tokens: Vec<String>,
    raw_word_lowers: Vec<String>,
    next_word_at: Vec<Option<usize>>,
    is_protected: Vec<bool>,
    sent_has_diacritics: bool,
    lattice: Vec<Vec<LatticeArc>>,
    /// Oracle path as `(pos, arc_idx)` pairs from `0` to `tokens.len()`.
    oracle_path: Vec<(usize, usize)>,
    is_clean_sent: bool,
}

#[derive(Clone)]
struct TrainSemiHyp {
    score: f32,
    prev2: String,
    prev1: String,
    back_pos: usize,
    back_hyp: usize,
    arc_idx: usize,
}

fn advance_ctx(prev1: &str, target_lowers: &[String]) -> (String, String) {
    match target_lowers.len() {
        0 => (String::new(), prev1.to_owned()),
        1 => (prev1.to_owned(), target_lowers[0].clone()),
        k => (target_lowers[k - 2].clone(), target_lowers[k - 1].clone()),
    }
}

fn decode_norm_beam10(
    model: &NormalizationModel,
    sent: &CachedNormSent,
    w_dense: &[f32; NORM_DENSE_DIM],
    w_sparse: &HashMap<u64, f32>,
    feat_buf: &mut Vec<u64>,
) -> Vec<(usize, usize)> {
    let n = sent.tokens.len();
    if n == 0 {
        return Vec::new();
    }
    let mut states: Vec<Vec<TrainSemiHyp>> = vec![Vec::new(); n + 1];
    states[0].push(TrainSemiHyp {
        score: 0.0,
        prev2: String::new(),
        prev1: String::new(),
        back_pos: 0,
        back_hyp: 0,
        arc_idx: 0,
    });

    for pos in 0..n {
        if states[pos].is_empty() {
            continue;
        }
        states[pos].sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.prev1.cmp(&b.prev1))
                .then_with(|| a.prev2.cmp(&b.prev2))
                .then_with(|| a.arc_idx.cmp(&b.arc_idx))
        });
        states[pos].truncate(10);
        let cur_beam = states[pos].clone();
        let is_prot = sent.is_protected[pos];

        for (a_idx, arc) in sent.lattice[pos].iter().enumerate() {
            let end_pos = arc.src_end;
            if end_pos <= pos || end_pos > n {
                continue;
            }
            let next1 = sent
                .next_word_at
                .get(end_pos)
                .copied()
                .flatten()
                .and_then(|wi| sent.raw_word_lowers.get(wi))
                .map_or("", String::as_str);

            for (h_idx, hyp) in cur_beam.iter().enumerate() {
                let (step_score, np2, np1) = if is_prot {
                    (0.0f32, hyp.prev2.clone(), hyp.prev1.clone())
                } else {
                    let dense = extract_norm_dense_features(
                        model,
                        &hyp.prev2,
                        &hyp.prev1,
                        next1,
                        arc,
                        sent.sent_has_diacritics,
                    );
                    let mut s = 0.0f32;
                    for k in 0..NORM_DENSE_DIM {
                        s += w_dense[k] * dense[k];
                    }
                    feat_buf.clear();
                    extract_norm_sparse_features(&hyp.prev2, &hyp.prev1, next1, arc, feat_buf);
                    for &h in feat_buf.iter() {
                        s += w_sparse.get(&h).copied().unwrap_or(0.0);
                    }
                    let (p2, p1) = advance_ctx(&hyp.prev1, &arc.target_lowers);
                    (s, p2, p1)
                };
                let total = hyp.score + step_score;
                if let Some(ex) = states[end_pos]
                    .iter_mut()
                    .find(|e| e.prev1 == np1 && e.prev2 == np2)
                {
                    if total > ex.score {
                        ex.score = total;
                        ex.back_pos = pos;
                        ex.back_hyp = h_idx;
                        ex.arc_idx = a_idx;
                    }
                } else {
                    states[end_pos].push(TrainSemiHyp {
                        score: total,
                        prev2: np2,
                        prev1: np1,
                        back_pos: pos,
                        back_hyp: h_idx,
                        arc_idx: a_idx,
                    });
                }
            }
        }
    }

    if states[n].is_empty() {
        return Vec::new();
    }
    states[n].sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.prev1.cmp(&b.prev1))
            .then_with(|| a.prev2.cmp(&b.prev2))
            .then_with(|| a.arc_idx.cmp(&b.arc_idx))
    });

    let mut chosen = Vec::new();
    let mut cur_pos = n;
    let mut cur_hyp = 0usize;
    while cur_pos > 0 {
        let Some(hyp) = states[cur_pos].get(cur_hyp) else {
            break;
        };
        chosen.push((hyp.back_pos, hyp.arc_idx));
        if hyp.back_pos >= cur_pos {
            break;
        }
        cur_pos = hyp.back_pos;
        cur_hyp = hyp.back_hyp;
    }
    chosen.reverse();
    chosen
}

fn collect_path_norm_features(
    model: &NormalizationModel,
    sent: &CachedNormSent,
    path: &[(usize, usize)],
    dense_out: &mut [f64; NORM_DENSE_DIM],
    sparse_out: &mut BTreeMap<u64, f64>,
    sign: f64,
    feat_buf: &mut Vec<u64>,
) {
    let mut prev2 = String::new();
    let mut prev1 = String::new();
    for &(pos, a_idx) in path {
        let arc = &sent.lattice[pos][a_idx];
        if sent.is_protected[pos] {
            continue;
        }
        let next1 = sent
            .next_word_at
            .get(arc.src_end)
            .copied()
            .flatten()
            .and_then(|wi| sent.raw_word_lowers.get(wi))
            .map_or("", String::as_str);
        let d = extract_norm_dense_features(
            model,
            &prev2,
            &prev1,
            next1,
            arc,
            sent.sent_has_diacritics,
        );
        for k in 0..NORM_DENSE_DIM {
            dense_out[k] += sign * f64::from(d[k]);
        }
        feat_buf.clear();
        extract_norm_sparse_features(&prev2, &prev1, next1, arc, feat_buf);
        for &h in feat_buf.iter() {
            *sparse_out.entry(h).or_insert(0.0) += sign;
        }
        let (np2, np1) = advance_ctx(&prev1, &arc.target_lowers);
        prev2 = np2;
        prev1 = np1;
    }
}

fn build_norm_cache_example(
    analyzer: &Analyzer,
    model: &NormalizationModel,
    clean_sent: &str,
    seed: u64,
) -> Option<CachedNormSent> {
    // Normalize curly apostrophes to ASCII `'` BEFORE clean-gold verification and synthetic noise
    // so apostrophe gold targets align cleanly with `span_norm.rs`'s ASCII `'` arcs!
    let norm_clean = normalize_curly_apostrophes(clean_sent);
    // Take first sentence segment (avoiding internal sentence-ending punctuation splits).
    let seg_text = norm_clean
        .split(['.', '!', '?', '…'])
        .map(str::trim)
        .find(|s| {
            let w = s.split_whitespace().count();
            (3..=20).contains(&w)
        })?;
    let scanned_words: Vec<&str> = scan_protected_tokens(seg_text)
        .into_iter()
        .filter(|t| t.class == TokenClass::Word)
        .map(|t| t.text)
        .collect();
    if !is_clean_turkish_gold_words_with_oov(analyzer, model, &scanned_words, 2) {
        return None;
    }
    let aligned = generate_aligned_synthetic_example(seg_text, seed, Some(analyzer));
    let n = aligned.noisy_tokens.len();
    if !(3..=22).contains(&n) {
        return None;
    }

    let tok_refs: Vec<&str> = aligned.noisy_tokens.iter().map(String::as_str).collect();
    let opts = NormalizeOptions::default();
    let lattice = build_sentence_lattice(analyzer, model, &tok_refs, &opts);
    if lattice.len() != n {
        return None;
    }
    if lattice.iter().all(|a| a.len() <= 1) {
        return None;
    }

    // Align every gold span to its exact oracle arc in the Semi-Markov lattice.
    let mut oracle_path = Vec::with_capacity(aligned.spans.len());
    for sp in &aligned.spans {
        let arcs = lattice.get(sp.src_start)?;
        let a_idx = arcs
            .iter()
            .position(|a| a.src_end == sp.src_end && a.target == sp.gold_target)
            .or_else(|| {
                let g_nc = strip_circumflex(&sp.gold_target);
                arcs.iter()
                    .position(|a| a.src_end == sp.src_end && strip_circumflex(&a.target) == g_nc)
            })?;
        oracle_path.push((sp.src_start, a_idx));
    }

    let mut is_protected = Vec::with_capacity(n);
    let mut raw_word_lowers = Vec::with_capacity(n);
    for t in &aligned.noisy_tokens {
        let sc = scan_protected_tokens(t);
        let prot = !(sc.len() == 1 && sc[0].class == TokenClass::Word);
        is_protected.push(prot);
        raw_word_lowers.push(if prot {
            String::new()
        } else {
            lm_lower_token(t)
        });
    }
    let mut next_word_at = vec![None; n + 1];
    let mut last_w = None;
    for i in (0..n).rev() {
        if !is_protected[i] {
            last_w = Some(i);
        }
        next_word_at[i] = last_w;
    }
    let sent_has_diacritics = aligned
        .noisy_tokens
        .iter()
        .zip(is_protected.iter())
        .any(|(t, &p)| !p && has_turkish_diacritic(t));

    Some(CachedNormSent {
        tokens: aligned.noisy_tokens,
        raw_word_lowers,
        next_word_at,
        is_protected,
        sent_has_diacritics,
        lattice,
        oracle_path,
        is_clean_sent: aligned.ops.is_empty(),
    })
}

fn train_s7_span_normalizer(
    cfg: &TrainConfig,
    analyzer: &Analyzer,
    stage3_model: &NormalizationModel,
    clean_sents: &[String],
) -> Result<PerceptronWeights, String> {
    let t0 = Instant::now();
    let n_threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
        .clamp(1, 8);
    let chunk_size = clean_sents.len().div_ceil(n_threads).max(1);

    let mut cached: Vec<CachedNormSent> = Vec::with_capacity(clean_sents.len());
    std::thread::scope(|scope| -> Result<(), String> {
        let mut handles = Vec::new();
        for (chunk_idx, chunk) in clean_sents.chunks(chunk_size).enumerate() {
            let base = chunk_idx * chunk_size;
            let seed_base = cfg.seed ^ 0x57_2026;
            handles.push(scope.spawn(move || {
                let mut local = Vec::with_capacity(chunk.len());
                for (offset, s) in chunk.iter().enumerate() {
                    let s_seed = seed_base.wrapping_add((base + offset) as u64 * 0x517C_C1B7);
                    if let Some(ex) = build_norm_cache_example(analyzer, stage3_model, s, s_seed) {
                        local.push(ex);
                    }
                }
                local
            }));
        }
        for h in handles {
            let part = h
                .join()
                .map_err(|_| "Stage 4 S7 cache worker thread panicked".to_owned())?;
            cached.extend(part);
        }
        Ok(())
    })?;

    let oov_id_sents = cached
        .iter()
        .filter(|s| {
            s.oracle_path.iter().any(|&(p, a_idx)| {
                let a = &s.lattice[p][a_idx];
                a.is_identity && !a.is_strict_valid && s.lattice[p].len() > 1
            })
        })
        .count();
    eprintln!(
        "[Stage 4 S7] cached {} clean-gold Semi-Markov training lattices ({} with competing unprotected OOV identity arcs) in {:.2}s",
        cached.len(),
        oov_id_sents,
        t0.elapsed().as_secs_f64()
    );

    // Two-phase co-calibrated structured MIRA/averaged perceptron for S7:
    // - Epoch 0 (dense-only warmup when `s7_epochs >= 2`): calibrates all 28 dense weights
    //   (`S0`, `S1`, `S4` deascii sync, bounded morph validity, modest merge parity) cleanly
    //   against clean-IV, noisy 7-channel, and unprotected OOV identity examples.
    // - Epochs 1..s7_epochs (joint dense + residual sparse): enables sparse updates (`0.35 * alpha`)
    //   with proximal L2 anchoring toward `w_dense_warmup` and sensible bounds (preventing `+9.08`
    //   morph-validity explosion and `+3.10/+3.20` merge over-firing).
    let mut w_dense = INIT_NORM_DENSE;
    let mut w_dense_anchor = INIT_NORM_DENSE;
    let mut d_acc = [0.0f64; NORM_DENSE_DIM];
    let mut w_sparse: HashMap<u64, f32> = HashMap::with_capacity(400_000);
    let mut s_acc: HashMap<u64, (f64, u64)> = HashMap::with_capacity(400_000);
    let mut upd_cnt: HashMap<u64, u32> = HashMap::with_capacity(400_000);
    let mut step = 0u64;
    let mut rng = Rng64::new(cfg.seed ^ 0x57_7777);
    let mut feat_buf: Vec<u64> = Vec::with_capacity(32);

    let mira_c = cfg.mira_c_s7;
    let mut order: Vec<usize> = (0..cached.len()).collect();
    for epoch in 0..cfg.s7_epochs {
        let warmup_dense_only = cfg.s7_epochs >= 2 && epoch == 0;
        let l2_anchor = if warmup_dense_only { 0.04f64 } else { 0.08f64 };
        rng.shuffle(&mut order);
        let mut sent_ok = 0usize;
        let mut updates = 0usize;
        for &idx in &order {
            step += 1;
            let sent = &cached[idx];
            let pred = decode_norm_beam10(stage3_model, sent, &w_dense, &w_sparse, &mut feat_buf);
            if pred == sent.oracle_path {
                sent_ok += 1;
                continue;
            }
            // Per-span Hamming error count between `pred` and `oracle_path` (balanced clean vs
            // noisy per-span weights, extra protection for OOV identity preservation).
            let mut span_errs = 0usize;
            let mut weighted_loss = 0.0f64;
            for &(g_pos, g_aidx) in &sent.oracle_path {
                if !pred.contains(&(g_pos, g_aidx)) {
                    span_errs += 1;
                    let g_arc = &sent.lattice[g_pos][g_aidx];
                    weighted_loss += if g_arc.is_identity && !g_arc.is_strict_valid {
                        4.8
                    } else if sent.is_clean_sent || g_arc.is_identity {
                        3.8
                    } else {
                        2.8
                    };
                }
            }
            if span_errs == 0 {
                sent_ok += 1;
                continue;
            }
            updates += 1;

            let mut diff_dense = [0.0f64; NORM_DENSE_DIM];
            let mut diff_sparse: BTreeMap<u64, f64> = BTreeMap::new();
            collect_path_norm_features(
                stage3_model,
                sent,
                &sent.oracle_path,
                &mut diff_dense,
                &mut diff_sparse,
                1.0,
                &mut feat_buf,
            );
            collect_path_norm_features(
                stage3_model,
                sent,
                &pred,
                &mut diff_dense,
                &mut diff_sparse,
                -1.0,
                &mut feat_buf,
            );

            let mut dot_wd = 0.0f64;
            let mut norm_sq = 0.0f64;
            for k in 0..NORM_DENSE_DIM {
                dot_wd += f64::from(w_dense[k]) * diff_dense[k];
                norm_sq += diff_dense[k] * diff_dense[k];
            }
            if !warmup_dense_only {
                for (&h, &v) in &diff_sparse {
                    if v.abs() < 1e-9 {
                        continue;
                    }
                    let cur = f64::from(w_sparse.get(&h).copied().unwrap_or(0.0));
                    dot_wd += cur * v;
                    norm_sq += v * v;
                }
            }
            if norm_sq <= 1e-9 {
                continue;
            }
            let margin_viol = (weighted_loss - dot_wd).max(0.0);
            let alpha = (margin_viol / norm_sq).clamp(0.0, mira_c);
            if alpha <= 1e-9 {
                continue;
            }

            let alpha_d = if warmup_dense_only {
                alpha * 0.25
            } else {
                alpha * 0.12
            };
            let s_prev = (step - 1) as f64;
            for k in 0..NORM_DENSE_DIM {
                let old = w_dense[k];
                let reg = l2_anchor * f64::from(old - w_dense_anchor[k]);
                let delta = alpha_d * (diff_dense[k] - reg);
                let mut next = old + delta as f32;
                // Sensible bounded domain invariants (no `+9.08` OOV collapse, no aggressive
                // `+3.10/+3.20` merge floors):
                next = match k {
                    0 => next.clamp(0.80, 5.0),     // mean_uni_norm
                    1 => next.clamp(0.0, 2.5),      // uni_present_ratio
                    2 => next.clamp(0.20, 2.5),     // bi_left
                    3 => next.clamp(0.0, 1.5),      // bi_prev2
                    4 => next.clamp(0.0, 1.5),      // bi_right
                    5 => next.clamp(0.0, 2.5),      // bi_internal
                    6 => next.clamp(0.10, 1.5),     // is_identity
                    7 => next.clamp(0.30, 1.80),    // clean_iv_identity
                    8 => next.clamp(0.0, 0.90),     // clean_iv_identity in diac sent
                    9 => next.clamp(0.50, 2.00),    // is_morph_valid (bounded!)
                    10 => next.clamp(0.20, 1.10),   // is_strict_valid (bounded!)
                    11 => next.clamp(0.05, 0.80),   // has_common_pos (bounded!)
                    12 => next.clamp(0.40, 2.20),   // proper_casing_bonus
                    13 => next.clamp(0.50, 2.40),   // apostrophe_bonus
                    14 => next.clamp(0.0, 2.0),     // casing_match
                    15 => next.clamp(-1.50, -0.05), // non_deasc_edit_distance
                    16 => next.clamp(0.40, 2.40),   // from_s6 (modest bound!)
                    17 => next.clamp(0.30, 2.20),   // from_s5
                    18 => next.clamp(0.30, 2.00),   // extra_src_tokens (modest bound!)
                    19 => next.clamp(-2.0, -0.10),  // merge_src_bi_lift
                    20 => next.clamp(-6.0, -2.50),  // split_valid_src_penalty
                    21 => next.clamp(-2.0, 0.0),    // op_prior_cost
                    22 => next.clamp(0.0, 1.5),     // min_morph_simplicity
                    23 => next.clamp(0.15, 2.0),    // oov_or_circ
                    24 => next.clamp(0.55, 2.50),   // deasc_s4_margin
                    25 => next.clamp(0.35, 2.80),   // deasc_s4_positive
                    26 => next.clamp(0.40, 2.50),   // preserves_tr_diacritics
                    27 => next.clamp(-0.30, 0.0),   // deasc_edit_count
                    _ => next,
                };
                let actual = f64::from(next - old);
                w_dense[k] = next;
                d_acc[k] += actual * s_prev;
            }
            if !warmup_dense_only {
                let alpha_s = alpha * 0.22;
                for (h, v) in diff_sparse {
                    if v.abs() < 1e-9 {
                        continue;
                    }
                    let delta = (alpha_s * v) as f32;
                    let cur = w_sparse.entry(h).or_insert(0.0);
                    let (sum, last) = s_acc.entry(h).or_insert((0.0, 0));
                    *sum += f64::from(*cur) * ((step - *last) as f64);
                    *last = step;
                    *cur = (*cur + delta).clamp(-1.50, 1.50);
                    let cnt = upd_cnt.entry(h).or_insert(0);
                    *cnt = cnt.saturating_add(1);
                }
            }
        }
        let exact = 100.0 * (sent_ok as f64) / (cached.len().max(1) as f64);
        eprintln!(
            "[Stage 4 S7] epoch {}/{}{}: sent_exact={:.2}% updates={} active_sparse={}",
            epoch + 1,
            cfg.s7_epochs,
            if warmup_dense_only {
                " (dense-warmup)"
            } else {
                ""
            },
            exact,
            updates,
            w_sparse.len()
        );
        if warmup_dense_only {
            eprintln!(
                "[Stage 4 S7] post-warmup dense: {:?}",
                w_dense
                    .iter()
                    .map(|x| (x * 1000.0).round() / 1000.0)
                    .collect::<Vec<_>>()
            );
            w_dense_anchor = w_dense;
            d_acc = [0.0f64; NORM_DENSE_DIM];
            step = 0;
        }
    }

    let denom = (step.max(1)) as f64;
    let mut avg_dense = vec![0.0f32; NORM_DENSE_DIM];
    for k in 0..NORM_DENSE_DIM {
        avg_dense[k] = (f64::from(w_dense[k]) - d_acc[k] / denom) as f32;
    }
    eprintln!(
        "[Stage 4 S7] learned dense: {:?}",
        avg_dense
            .iter()
            .map(|x| (x * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>()
    );

    let min_upd = if cached.len() >= 55_000 { 2u32 } else { 1u32 };
    let mut avg_sparse: Vec<(u64, f32)> = w_sparse
        .into_iter()
        .filter_map(|(h, cur)| {
            if upd_cnt.get(&h).copied().unwrap_or(0) < min_upd {
                return None;
            }
            let (mut sum, last) = s_acc.get(&h).copied().unwrap_or((0.0, 0));
            sum += f64::from(cur) * ((step - last) as f64);
            let avg = (sum / denom) as f32;
            (avg.is_finite() && avg.abs() >= 1e-4).then_some((h, avg))
        })
        .collect();
    avg_sparse.sort_unstable_by(|a, b| b.1.abs().total_cmp(&a.1.abs()).then_with(|| a.0.cmp(&b.0)));
    avg_sparse.truncate(cfg.max_norm_sparse);
    avg_sparse.sort_unstable_by_key(|&(h, _)| h);

    eprintln!(
        "[Stage 4 S7] finished in {:.2}s: kept {} sparse weights (min_upd={})",
        t0.elapsed().as_secs_f64(),
        avg_sparse.len(),
        min_upd
    );
    Ok((avg_dense, avg_sparse))
}

// ============================================================================
// Section 7: KKNR Intermediate Serialization, Quantization Fidelity & Dev Eval
// ============================================================================

fn write_u32(w: &mut impl Write, v: u32) -> Result<(), String> {
    w.write_all(&v.to_le_bytes())
        .map_err(|e| format!("raw write error: {e}"))
}
fn write_u16(w: &mut impl Write, v: u16) -> Result<(), String> {
    w.write_all(&v.to_le_bytes())
        .map_err(|e| format!("raw write error: {e}"))
}
fn write_u64(w: &mut impl Write, v: u64) -> Result<(), String> {
    w.write_all(&v.to_le_bytes())
        .map_err(|e| format!("raw write error: {e}"))
}
fn write_f32(w: &mut impl Write, v: f32) -> Result<(), String> {
    w.write_all(&v.to_le_bytes())
        .map_err(|e| format!("raw write error: {e}"))
}
fn write_str(w: &mut impl Write, s: &str) -> Result<(), String> {
    let len = u32::try_from(s.len()).map_err(|_| "string exceeds u32::MAX".to_string())?;
    write_u32(w, len)?;
    w.write_all(s.as_bytes())
        .map_err(|e| format!("raw write error: {e}"))
}

fn read_u32(r: &mut impl Read) -> Result<u32, String> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)
        .map_err(|e| format!("raw read error: {e}"))?;
    Ok(u32::from_le_bytes(b))
}
fn read_u16(r: &mut impl Read) -> Result<u16, String> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)
        .map_err(|e| format!("raw read error: {e}"))?;
    Ok(u16::from_le_bytes(b))
}
fn read_u64(r: &mut impl Read) -> Result<u64, String> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)
        .map_err(|e| format!("raw read error: {e}"))?;
    Ok(u64::from_le_bytes(b))
}
fn read_f32(r: &mut impl Read) -> Result<f32, String> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)
        .map_err(|e| format!("raw read error: {e}"))?;
    Ok(f32::from_le_bytes(b))
}
fn read_str(r: &mut impl Read) -> Result<String, String> {
    let len = read_u32(r)? as usize;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)
        .map_err(|e| format!("raw read error: {e}"))?;
    String::from_utf8(buf).map_err(|e| format!("invalid UTF-8 in raw intermediate: {e}"))
}

fn save_raw_intermediate(path: &Path, input: &Kkn1BuildInput) -> Result<(), String> {
    reject_path_inside_repo(path)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    let f = File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
    let mut w = BufWriter::with_capacity(256 * 1024, f);
    w.write_all(&RAW_MAGIC)
        .map_err(|e| format!("raw write error: {e}"))?;
    write_u32(&mut w, RAW_VERSION)?;
    write_u16(&mut w, input.flags)?;
    write_u64(&mut w, input.char_schema_hash)?;
    write_u64(&mut w, input.deasc_schema_hash)?;
    write_u64(&mut w, input.norm_schema_hash)?;
    write_f32(&mut w, input.uni_logp_min)?;
    write_f32(&mut w, input.uni_logp_max)?;
    write_f32(&mut w, input.bi_missing_penalty)?;

    write_u32(&mut w, input.unigrams.len() as u32)?;
    for u in &input.unigrams {
        write_str(&mut w, &u.word)?;
        write_f32(&mut w, u.logp)?;
        write_u16(&mut w, u.casing_role)?;
    }
    write_u32(&mut w, input.bigrams.len() as u32)?;
    for b in &input.bigrams {
        write_str(&mut w, &b.prev)?;
        write_str(&mut w, &b.curr)?;
        write_f32(&mut w, b.lift)?;
    }
    for &t in &input.char_transitions {
        write_f32(&mut w, t)?;
    }
    write_u32(&mut w, input.char_weights.len() as u32)?;
    for &(h, v) in &input.char_weights {
        write_u64(&mut w, h)?;
        write_f32(&mut w, v)?;
    }
    write_u32(&mut w, input.foreign_keep.len() as u32)?;
    for s in &input.foreign_keep {
        write_str(&mut w, s)?;
    }
    write_u32(&mut w, input.brands.len() as u32)?;
    for (k, v) in &input.brands {
        write_str(&mut w, k)?;
        write_str(&mut w, v)?;
    }
    write_u32(&mut w, input.deasc_dense.len() as u32)?;
    for &v in &input.deasc_dense {
        write_f32(&mut w, v)?;
    }
    write_u32(&mut w, input.deasc_sparse.len() as u32)?;
    for &(h, v) in &input.deasc_sparse {
        write_u64(&mut w, h)?;
        write_f32(&mut w, v)?;
    }
    write_u32(&mut w, input.consonant_skeletons.len() as u32)?;
    for (skel, targets) in &input.consonant_skeletons {
        write_str(&mut w, skel)?;
        write_u32(&mut w, targets.len() as u32)?;
        for t in targets {
            write_str(&mut w, t)?;
        }
    }
    write_u32(&mut w, input.splits.len() as u32)?;
    for (k, v) in &input.splits {
        write_str(&mut w, k)?;
        write_str(&mut w, v)?;
    }
    write_u32(&mut w, input.merges.len() as u32)?;
    for (l, r, m) in &input.merges {
        write_str(&mut w, l)?;
        write_str(&mut w, r)?;
        write_str(&mut w, m)?;
    }
    write_u32(&mut w, input.norm_dense.len() as u32)?;
    for &v in &input.norm_dense {
        write_f32(&mut w, v)?;
    }
    write_u32(&mut w, input.norm_sparse.len() as u32)?;
    for &(h, v) in &input.norm_sparse {
        write_u64(&mut w, h)?;
        write_f32(&mut w, v)?;
    }
    w.flush()
        .map_err(|e| format!("flush {}: {e}", path.display()))
}

fn load_raw_intermediate(path: &Path) -> Result<Kkn1BuildInput, String> {
    let f = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut r = BufReader::with_capacity(256 * 1024, f);
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)
        .map_err(|e| format!("read magic: {e}"))?;
    if magic != RAW_MAGIC {
        return Err(format!("invalid KKNR magic: {magic:?}"));
    }
    let ver = read_u32(&mut r)?;
    if ver != RAW_VERSION {
        return Err(format!("unsupported KKNR version: {ver}"));
    }
    let flags = read_u16(&mut r)?;
    let char_schema_hash = read_u64(&mut r)?;
    let deasc_schema_hash = read_u64(&mut r)?;
    let norm_schema_hash = read_u64(&mut r)?;
    let uni_logp_min = read_f32(&mut r)?;
    let uni_logp_max = read_f32(&mut r)?;
    let bi_missing_penalty = read_f32(&mut r)?;

    let uni_n = read_u32(&mut r)? as usize;
    let mut unigrams = Vec::with_capacity(uni_n);
    for _ in 0..uni_n {
        unigrams.push(UnigramInput {
            word: read_str(&mut r)?,
            logp: read_f32(&mut r)?,
            casing_role: read_u16(&mut r)?,
        });
    }
    let bi_n = read_u32(&mut r)? as usize;
    let mut bigrams = Vec::with_capacity(bi_n);
    for _ in 0..bi_n {
        bigrams.push(BigramInput {
            prev: read_str(&mut r)?,
            curr: read_str(&mut r)?,
            lift: read_f32(&mut r)?,
        });
    }
    let mut char_transitions = [0.0f32; CHAR_TRANSITION_COUNT];
    for slot in &mut char_transitions {
        *slot = read_f32(&mut r)?;
    }
    let cw_n = read_u32(&mut r)? as usize;
    let mut char_weights = Vec::with_capacity(cw_n);
    for _ in 0..cw_n {
        char_weights.push((read_u64(&mut r)?, read_f32(&mut r)?));
    }
    let fk_n = read_u32(&mut r)? as usize;
    let mut foreign_keep = Vec::with_capacity(fk_n);
    for _ in 0..fk_n {
        foreign_keep.push(read_str(&mut r)?);
    }
    let br_n = read_u32(&mut r)? as usize;
    let mut brands = Vec::with_capacity(br_n);
    for _ in 0..br_n {
        brands.push((read_str(&mut r)?, read_str(&mut r)?));
    }
    let dd_n = read_u32(&mut r)? as usize;
    let mut deasc_dense = Vec::with_capacity(dd_n);
    for _ in 0..dd_n {
        deasc_dense.push(read_f32(&mut r)?);
    }
    let ds_n = read_u32(&mut r)? as usize;
    let mut deasc_sparse = Vec::with_capacity(ds_n);
    for _ in 0..ds_n {
        deasc_sparse.push((read_u64(&mut r)?, read_f32(&mut r)?));
    }
    let sk_n = read_u32(&mut r)? as usize;
    let mut consonant_skeletons = Vec::with_capacity(sk_n);
    for _ in 0..sk_n {
        let skel = read_str(&mut r)?;
        let tn = read_u32(&mut r)? as usize;
        let mut targets = Vec::with_capacity(tn);
        for _ in 0..tn {
            targets.push(read_str(&mut r)?);
        }
        consonant_skeletons.push((skel, targets));
    }
    let sp_n = read_u32(&mut r)? as usize;
    let mut splits = Vec::with_capacity(sp_n);
    for _ in 0..sp_n {
        splits.push((read_str(&mut r)?, read_str(&mut r)?));
    }
    let mg_n = read_u32(&mut r)? as usize;
    let mut merges = Vec::with_capacity(mg_n);
    for _ in 0..mg_n {
        merges.push((read_str(&mut r)?, read_str(&mut r)?, read_str(&mut r)?));
    }
    let nd_n = read_u32(&mut r)? as usize;
    let mut norm_dense = Vec::with_capacity(nd_n);
    for _ in 0..nd_n {
        norm_dense.push(read_f32(&mut r)?);
    }
    let ns_n = read_u32(&mut r)? as usize;
    let mut norm_sparse = Vec::with_capacity(ns_n);
    for _ in 0..ns_n {
        norm_sparse.push((read_u64(&mut r)?, read_f32(&mut r)?));
    }

    Ok(Kkn1BuildInput {
        flags,
        char_schema_hash,
        deasc_schema_hash,
        norm_schema_hash,
        uni_logp_min,
        uni_logp_max,
        bi_missing_penalty,
        unigrams,
        bigrams,
        char_transitions,
        char_weights,
        foreign_keep,
        brands,
        deasc_dense,
        deasc_sparse,
        consonant_skeletons,
        splits,
        merges,
        norm_dense,
        norm_sparse,
    })
}

fn compute_fidelity(pairs: &[(f64, f64)]) -> (f64, f64, f64) {
    if pairs.is_empty() {
        return (1.0, 0.0, 0.0);
    }
    let n = pairs.len() as f64;
    let mean_x = pairs.iter().map(|&(x, _)| x).sum::<f64>() / n;
    let mean_y = pairs.iter().map(|&(_, y)| y).sum::<f64>() / n;
    let mut num = 0.0f64;
    let mut den_x = 0.0f64;
    let mut den_y = 0.0f64;
    let mut sq_err = 0.0f64;
    let mut max_err = 0.0f64;
    for &(x, y) in pairs {
        let dx = x - mean_x;
        let dy = y - mean_y;
        num += dx * dy;
        den_x += dx * dx;
        den_y += dy * dy;
        let e = (x - y).abs();
        sq_err += e * e;
        if e > max_err {
            max_err = e;
        }
    }
    let r = if den_x > 0.0 && den_y > 0.0 {
        num / (den_x * den_y).sqrt()
    } else {
        1.0
    };
    (r, (sq_err / n).sqrt(), max_err)
}

fn print_quant_fidelity_report(input: &Kkn1BuildInput, model: &NormalizationModel) {
    println!("=== f32 vs u8/i16 Quantization Fidelity ===");
    let mut s0_pairs: Vec<(f64, f64)> = Vec::with_capacity(input.unigrams.len());
    let mut role_mismatches = 0usize;
    for u in &input.unigrams {
        if let Some((qlp, qrole)) = model.unigram(&u.word) {
            s0_pairs.push((f64::from(u.logp), f64::from(qlp)));
            if qrole.raw() != u.casing_role {
                role_mismatches += 1;
            }
        }
    }
    let (r0, rms0, max0) = compute_fidelity(&s0_pairs);
    println!(
        "  S0 unigram ({:>7}): pearson_r={:.8} rms_err={:.6e} max_err={:.6e} role_mismatches={}",
        s0_pairs.len(),
        r0,
        rms0,
        max0,
        role_mismatches
    );

    let s1_pairs: Vec<(f64, f64)> = input
        .bigrams
        .iter()
        .map(|b| {
            (
                f64::from(b.lift),
                f64::from(model.bigram_lift(&b.prev, &b.curr)),
            )
        })
        .collect();
    let (r1, rms1, max1) = compute_fidelity(&s1_pairs);
    println!(
        "  S1 bigrams ({:>7}): pearson_r={:.8} rms_err={:.6e} max_err={:.6e}",
        s1_pairs.len(),
        r1,
        rms1,
        max1
    );

    let s2_pairs: Vec<(f64, f64)> = input
        .char_weights
        .iter()
        .map(|&(h, w)| (f64::from(w), f64::from(model.char_weight(h))))
        .collect();
    let (r2, rms2, max2) = compute_fidelity(&s2_pairs);
    println!(
        "  S2 char    ({:>7}): pearson_r={:.8} rms_err={:.6e} max_err={:.6e}",
        s2_pairs.len(),
        r2,
        rms2,
        max2
    );

    let s4_pairs: Vec<(f64, f64)> = input
        .deasc_sparse
        .iter()
        .map(|&(h, w)| (f64::from(w), f64::from(model.deasc_sparse(h))))
        .collect();
    let (r4, rms4, max4) = compute_fidelity(&s4_pairs);
    println!(
        "  S4 deasc   ({:>7}): pearson_r={:.8} rms_err={:.6e} max_err={:.6e}",
        s4_pairs.len(),
        r4,
        rms4,
        max4
    );

    let s7_pairs: Vec<(f64, f64)> = input
        .norm_sparse
        .iter()
        .map(|&(h, w)| (f64::from(w), f64::from(model.norm_sparse(h))))
        .collect();
    let (r7, rms7, max7) = compute_fidelity(&s7_pairs);
    println!(
        "  S7 norm    ({:>7}): pearson_r={:.8} rms_err={:.6e} max_err={:.6e}",
        s7_pairs.len(),
        r7,
        rms7,
        max7
    );
}

fn word_levenshtein<T: PartialEq>(gold: &[T], pred: &[T]) -> usize {
    let n = gold.len();
    let m = pred.len();
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut dp: Vec<usize> = (0..=m).collect();
    for (i, g) in gold.iter().enumerate() {
        let mut prev_diag = dp[0];
        dp[0] = i + 1;
        for (j, p) in pred.iter().enumerate() {
            let saved = dp[j + 1];
            let sub = prev_diag + usize::from(g != p);
            dp[j + 1] = (saved + 1).min(dp[j] + 1).min(sub);
            prev_diag = saved;
        }
    }
    dp[m]
}

fn evaluate_on_dev_splits(
    cfg: &TrainConfig,
    analyzer: &Analyzer,
    model: Arc<NormalizationModel>,
    dev_path: Option<&Path>,
    trmor_dev_sents: &[String],
) -> Result<(), String> {
    let norm = Normalizer::with_model(analyzer, Arc::clone(&model));

    if let Some(dp) = dev_path {
        reject_forbidden_corpus_path(dp)?;
        let f = File::open(dp).map_err(|e| format!("open {}: {e}", dp.display()))?;
        let reader = BufReader::new(f);
        let raw_cap = cfg
            .dev_sents
            .saturating_add(cfg.dev_sents / 2)
            .max(cfg.dev_sents);
        let mut raw_dev_lines: Vec<String> = Vec::with_capacity(raw_cap);
        for line_res in reader.lines() {
            let line = line_res.map_err(|e| format!("read {}: {e}", dp.display()))?;
            let norm_line = normalize_curly_apostrophes(&line).into_owned();
            let wcnt = norm_line.split_whitespace().count();
            if (4..=24).contains(&wcnt) {
                raw_dev_lines.push(norm_line);
                if raw_dev_lines.len() >= raw_cap {
                    break;
                }
            }
        }

        // Deduplicate dev_fw2 lines against `train.txt` using compact 64-bit hashes (~64 KB RAM).
        let mut dedup_removed = 0usize;
        let dev_lines: Vec<String> = if let Some(ref tp) = cfg.train_path {
            reject_forbidden_corpus_path(tp)?;
            let mut dev_hashes: HashSet<u64> = raw_dev_lines
                .iter()
                .map(|l| fnv1a_64(l.as_bytes()))
                .collect();
            let mut train_hits: HashSet<u64> = HashSet::new();
            if let Ok(tf) = File::open(tp) {
                let tr = BufReader::with_capacity(512 * 1024, tf);
                for line_res in tr.lines() {
                    let Ok(tline) = line_res else {
                        break;
                    };
                    let norm_t = normalize_curly_apostrophes(&tline);
                    let h = fnv1a_64(norm_t.as_bytes());
                    if dev_hashes.remove(&h) {
                        train_hits.insert(h);
                        if dev_hashes.is_empty() {
                            break;
                        }
                    }
                }
            }
            let mut kept = Vec::with_capacity(cfg.dev_sents);
            for l in raw_dev_lines {
                if train_hits.contains(&fnv1a_64(l.as_bytes())) {
                    dedup_removed += 1;
                    continue;
                }
                kept.push(l);
                if kept.len() >= cfg.dev_sents {
                    break;
                }
            }
            kept
        } else {
            raw_dev_lines.truncate(cfg.dev_sents);
            raw_dev_lines
        };

        // 1. Multi-regime Deasciify (100% / 50% / 25% / intra-word partial / Clean-IV 0% / Foreign-keep) on dev_fw2.
        let mut deasc_100_ok = 0usize;
        let mut deasc_100_nc_ok = 0usize;
        let mut deasc_100_tot = 0usize;
        let mut deasc_50_ok = 0usize;
        let mut deasc_50_nc_ok = 0usize;
        let mut deasc_50_tot = 0usize;
        let mut deasc_25_ok = 0usize;
        let mut deasc_25_nc_ok = 0usize;
        let mut deasc_25_tot = 0usize;
        let mut deasc_part_ok = 0usize;
        let mut deasc_part_nc_ok = 0usize;
        let mut deasc_part_tot = 0usize;
        let mut clean_tok_ok = 0usize;
        let mut clean_tok_tot = 0usize;
        let mut clean_iv_strict_ok = 0usize;
        let mut clean_iv_strict_tot = 0usize;
        let mut foreign_ok = 0usize;
        let mut foreign_tot = 0usize;
        let mut oov_ok = 0usize;
        let mut oov_tot = 0usize;
        let mut norm_clean_ok = 0usize;
        let mut norm_clean_tot = 0usize;
        let mut norm_oov_for_ok = 0usize;
        let mut norm_oov_for_tot = 0usize;
        let mut norm_oov_for_errs: Vec<(String, String)> = Vec::new();
        let mut norm_deasc_100_ok = 0usize;
        let mut norm_deasc_100_tot = 0usize;
        let mut norm_deasc_standalone_ok = 0usize;
        let mut norm_vs_stand_errs: Vec<(String, String, String)> = Vec::new();

        let mut deasc_errs: Vec<(String, String, String)> = Vec::new();
        let mut deasc_rank_errs: Vec<(String, String, String, String)> = Vec::new();
        let mut clean_iv_errs: Vec<(String, String)> = Vec::new();
        let mut deasc_miss_circ = 0usize;
        let mut deasc_miss_gold_oov = 0usize;
        let mut deasc_miss_not_in_cands = 0usize;
        let mut deasc_miss_rank = 0usize;
        let mut oov_errs: Vec<(String, String, String)> = Vec::new();
        let mut dev_rng = Rng64::new(cfg.seed ^ 0xDE45_C0DE);
        let mut deasc_elapsed = std::time::Duration::ZERO;
        let mut deasc_speed_toks = 0usize;
        let debug_dev = env::var("DEBUG_DEV_ERRORS").ok().as_deref() == Some("1");
        let deasc_dbg_opts = DeasciifyOptions::default();
        for (idx, line) in dev_lines.iter().enumerate() {
            let folded = fold_diacritics_keep_case(line);
            let t_d = Instant::now();
            let out_folded = norm.deasciify(&folded);
            let out_clean = norm.deasciify(line);
            deasc_elapsed += t_d.elapsed();
            deasc_speed_toks += folded.split_whitespace().count();

            let g_toks: Vec<&str> = line.split_whitespace().collect();
            let p_fold: Vec<&str> = out_folded.split_whitespace().collect();
            let p_clean: Vec<&str> = out_clean.split_whitespace().collect();
            if g_toks.len() == p_fold.len() {
                for (&g, &p) in g_toks.iter().zip(p_fold.iter()) {
                    if has_turkish_diacritic(g) {
                        deasc_100_tot += 1;
                        if kucult(&strip_circumflex(g)) == kucult(&strip_circumflex(p)) {
                            deasc_100_nc_ok += 1;
                        }
                        if kucult(g) == kucult(p) {
                            deasc_100_ok += 1;
                        } else {
                            if deasc_errs.len() < 40 {
                                deasc_errs.push((
                                    fold_diacritics_keep_case(g),
                                    g.to_owned(),
                                    p.to_owned(),
                                ));
                            }
                            if debug_dev {
                                let g_sc = strip_circumflex(g);
                                let p_sc = strip_circumflex(p);
                                if kucult(&g_sc) == kucult(&p_sc) {
                                    deasc_miss_circ += 1;
                                } else {
                                    let g_core = g.trim_matches(|c: char| !c.is_alphabetic());
                                    let p_core = p.trim_matches(|c: char| !c.is_alphabetic());
                                    let f_core = fold_diacritics_keep_case(g_core);
                                    let g_strict = !g_core.is_empty()
                                        && analyzer
                                            .analyze_with_mode(g_core, AnalysisMode::Strict)
                                            .iter()
                                            .any(|a| !analyzer.is_vulgar_analysis(a));
                                    if !g_strict {
                                        deasc_miss_gold_oov += 1;
                                    } else {
                                        let cands = generate_deasc_candidates(
                                            analyzer,
                                            &model,
                                            &f_core,
                                            &deasc_dbg_opts,
                                        );
                                        let in_c = cands
                                            .iter()
                                            .any(|c| kucult(&c.surface) == kucult(g_core));
                                        if !in_c {
                                            deasc_miss_not_in_cands += 1;
                                        } else {
                                            deasc_miss_rank += 1;
                                        }
                                        if deasc_rank_errs.len() < 30 {
                                            let csum: Vec<String> = cands
                                                .iter()
                                                .take(5)
                                                .map(|c| {
                                                    let u = model
                                                        .unigram(&c.lower)
                                                        .map_or(-1.0, |(lp, _)| lp);
                                                    format!(
                                                        "{}(id={} mv={} sv={} cp={} vp={} oov={} sec={} u={:.1} ru={:.2})",
                                                        c.surface,
                                                        u8::from(c.is_identity),
                                                        u8::from(c.is_morph_valid),
                                                        u8::from(c.is_strict_valid),
                                                        u8::from(c.has_common_pos),
                                                        u8::from(c.verified_proper),
                                                        u8::from(c.is_oov_harmony),
                                                        u8::from(c.is_secim_preferred),
                                                        u,
                                                        c.root_uni_norm,
                                                    )
                                                })
                                                .collect();
                                            deasc_rank_errs.push((
                                                f_core,
                                                g_core.to_owned(),
                                                p_core.to_owned(),
                                                format!("in_cands={in_c} [{}]", csum.join(" | ")),
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        if idx < 2000
                            && g.chars().all(char::is_alphabetic)
                            && !is_mixed_case(g)
                            && !g
                                .chars()
                                .any(|c| matches!(c, 'â' | 'Â' | 'î' | 'Î' | 'û' | 'Û'))
                            && analyzer
                                .analyze_with_mode(g, AnalysisMode::Strict)
                                .is_empty()
                        {
                            oov_tot += 1;
                            let folded_g = fold_diacritics_keep_case(g);
                            let oov_pred = decode_oov_harmony(&model, &folded_g, 1);
                            if oov_pred
                                .first()
                                .is_some_and(|(s, _)| kucult(s) == kucult(g))
                            {
                                oov_ok += 1;
                            } else if oov_errs.len() < 25 {
                                let ps = oov_pred.first().map_or("<none>", |(s, _)| s.as_str());
                                oov_errs.push((folded_g, g.to_owned(), ps.to_owned()));
                            }
                        }
                    } else if g.is_ascii()
                        && g.chars().all(char::is_alphabetic)
                        && model.is_foreign_keep(&g.to_ascii_lowercase())
                    {
                        foreign_tot += 1;
                        if g.eq_ignore_ascii_case(p) {
                            foreign_ok += 1;
                        }
                    }
                }
            }
            if g_toks.len() == p_clean.len() {
                for (&g, &p) in g_toks.iter().zip(p_clean.iter()) {
                    clean_tok_tot += 1;
                    let g_core = g.trim_matches(|c: char| !c.is_alphabetic());
                    let is_strict_iv = !g_core.is_empty()
                        && analyzer
                            .analyze_with_mode(g_core, AnalysisMode::Strict)
                            .iter()
                            .any(|a| !analyzer.is_vulgar_analysis(a));
                    if is_strict_iv {
                        clean_iv_strict_tot += 1;
                        if g == p {
                            clean_iv_strict_ok += 1;
                        }
                    }
                    if g == p {
                        clean_tok_ok += 1;
                    } else if debug_dev && clean_iv_errs.len() < 25 {
                        clean_iv_errs.push((g.to_owned(), p.to_owned()));
                    }
                }
            }

            // Mixed 50%, 25%, intra-word partial, Normalizer Pure Deascii, Clean-IV, and
            // Unprotected OOV Foreign-keep (outside S3!) dev tracks on first 1,500 dev lines.
            if idx < 1_500 && has_turkish_diacritic(line) {
                let norm_clean_out = norm.normalize(line);
                let nc_toks: Vec<&str> = norm_clean_out.split_whitespace().collect();
                if nc_toks.len() == g_toks.len() {
                    for (&g, &p) in g_toks.iter().zip(nc_toks.iter()) {
                        let g_lo = lm_lower_token(g);
                        let g_ascii = ascii_katla(g);
                        let in_s3 = model.is_foreign_keep(&g_ascii)
                            || model.canonical_brand(&g_lo).is_some()
                            || split_apostrophe(g).is_some_and(|(st, _)| {
                                model.is_foreign_keep(&ascii_katla(st))
                                    || model.canonical_brand(&lm_lower_token(st)).is_some()
                            });
                        let is_strict_iv = analyzer
                            .analyze_with_mode(g, AnalysisMode::Strict)
                            .iter()
                            .any(|a| !analyzer.is_vulgar_analysis(a));
                        if is_strict_iv {
                            norm_clean_tot += 1;
                            if g == p {
                                norm_clean_ok += 1;
                            }
                        } else if !in_s3
                            && !has_turkish_diacritic(g)
                            && is_clean_oov_gold_token(analyzer, &model, g, false, true)
                            && (has_foreign_ortho_cue_word(&g_ascii)
                                || is_title_case(g)
                                || split_apostrophe(g).is_some_and(|(st, _)| is_title_case(st)))
                        {
                            norm_oov_for_tot += 1;
                            if kucult(g) == kucult(p) {
                                norm_oov_for_ok += 1;
                            } else if norm_oov_for_errs.len() < 25 {
                                norm_oov_for_errs.push((g.to_owned(), p.to_owned()));
                            }
                        }
                    }
                }
                let norm_folded_out = norm.normalize(&folded);
                let nf_toks: Vec<&str> = norm_folded_out.split_whitespace().collect();
                if nf_toks.len() == g_toks.len() && p_fold.len() == g_toks.len() {
                    for ((&g, &pn), &pd) in g_toks.iter().zip(nf_toks.iter()).zip(p_fold.iter()) {
                        if has_turkish_diacritic(g) {
                            norm_deasc_100_tot += 1;
                            let n_ok = kucult(g) == kucult(pn);
                            let d_ok = kucult(g) == kucult(pd);
                            if n_ok {
                                norm_deasc_100_ok += 1;
                            }
                            if d_ok {
                                norm_deasc_standalone_ok += 1;
                            }
                            if d_ok && !n_ok && norm_vs_stand_errs.len() < 25 {
                                norm_vs_stand_errs.push((
                                    fold_diacritics_keep_case(g),
                                    g.to_owned(),
                                    pn.to_owned(),
                                ));
                            }
                        }
                    }
                }
                for (prob, ok_acc, nc_acc, tot_acc) in [
                    (
                        0.50,
                        &mut deasc_50_ok,
                        &mut deasc_50_nc_ok,
                        &mut deasc_50_tot,
                    ),
                    (
                        0.25,
                        &mut deasc_25_ok,
                        &mut deasc_25_nc_ok,
                        &mut deasc_25_tot,
                    ),
                ] {
                    let mut mixed_toks = Vec::with_capacity(g_toks.len());
                    let mut dropped_mask = Vec::with_capacity(g_toks.len());
                    for &g in &g_toks {
                        if has_turkish_diacritic(g) && dev_rng.next_f64() < prob {
                            mixed_toks.push(fold_diacritics_keep_case(g));
                            dropped_mask.push(true);
                        } else {
                            mixed_toks.push(g.to_owned());
                            dropped_mask.push(false);
                        }
                    }
                    let pred_mixed = norm.deasciify(&mixed_toks.join(" "));
                    let p_toks: Vec<&str> = pred_mixed.split_whitespace().collect();
                    if p_toks.len() == g_toks.len() {
                        for ((&g, &p), &was_drop) in
                            g_toks.iter().zip(p_toks.iter()).zip(dropped_mask.iter())
                        {
                            if was_drop {
                                *tot_acc += 1;
                                if kucult(g) == kucult(p) {
                                    *ok_acc += 1;
                                }
                                if kucult(&strip_circumflex(g)) == kucult(&strip_circumflex(p)) {
                                    *nc_acc += 1;
                                }
                            }
                        }
                    }
                }
                let mut part_toks = Vec::with_capacity(g_toks.len());
                let mut part_mask = Vec::with_capacity(g_toks.len());
                for &g in &g_toks {
                    if let Some(pw) = fold_partial_diacritics_word(g, &mut dev_rng) {
                        part_toks.push(pw);
                        part_mask.push(true);
                    } else {
                        part_toks.push(g.to_owned());
                        part_mask.push(false);
                    }
                }
                if part_mask.iter().any(|&m| m) {
                    let pred_part = norm.deasciify(&part_toks.join(" "));
                    let p_toks: Vec<&str> = pred_part.split_whitespace().collect();
                    if p_toks.len() == g_toks.len() {
                        for ((&g, &p), &was_part) in
                            g_toks.iter().zip(p_toks.iter()).zip(part_mask.iter())
                        {
                            if was_part {
                                deasc_part_tot += 1;
                                if kucult(g) == kucult(p) {
                                    deasc_part_ok += 1;
                                }
                                if kucult(&strip_circumflex(g)) == kucult(&strip_circumflex(p)) {
                                    deasc_part_nc_ok += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        let deasc_tps = (deasc_speed_toks as f64) / deasc_elapsed.as_secs_f64().max(1e-9) * 2.0;

        // 2. 7-channel synthetic Normalizer eval on dev_fw2 with fresh Analyzer (honest cold-cache
        //    throughput!) and per-channel accuracy breakdown.
        let synth_n = dev_lines.len().min(2_000);
        let synth_examples: Vec<SyntheticExample> = dev_lines
            .iter()
            .take(synth_n)
            .enumerate()
            .map(|(idx, line)| {
                let aligned = generate_aligned_synthetic_example(
                    line,
                    (cfg.seed ^ 0xDE00) + idx as u64,
                    Some(analyzer),
                );
                let noisy = aligned.noisy_tokens.join(" ");
                let gold = aligned
                    .spans
                    .iter()
                    .map(|s| s.gold_target.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                SyntheticExample {
                    noisy,
                    gold,
                    ops: aligned.ops,
                }
            })
            .collect();
        let fresh_az = Analyzer::new();
        let fresh_norm = Normalizer::with_model(&fresh_az, Arc::clone(&model));
        let mut gold_words = 0usize;
        let mut edits_cs = 0usize;
        let mut edits_ci = 0usize;
        let mut sent_exact_cs = 0usize;
        let mut sent_exact_ci = 0usize;
        let mut norm_speed_toks = 0usize;
        let mut norm_preds: Vec<String> = Vec::with_capacity(synth_examples.len());
        let t_norm = Instant::now();
        for ex in &synth_examples {
            norm_preds.push(fresh_norm.normalize(&ex.noisy));
            norm_speed_toks += ex.noisy.split_whitespace().count();
        }
        let norm_tps = (norm_speed_toks as f64) / t_norm.elapsed().as_secs_f64().max(1e-9);

        // Per-channel stats: (sents, exact_ci, gold_words, edits_ci, edits_cs)
        let mut ch_stats: BTreeMap<&'static str, (usize, usize, usize, usize, usize)> =
            BTreeMap::new();
        for (ex, pred) in synth_examples.iter().zip(norm_preds.iter()) {
            let g_toks: Vec<&str> = ex.gold.split_whitespace().collect();
            let p_toks: Vec<&str> = pred.split_whitespace().collect();
            let gw = g_toks.len();
            let ecs = word_levenshtein(&g_toks, &p_toks);
            let g_lo: Vec<String> = g_toks.iter().map(|t| kucult(t)).collect();
            let p_lo: Vec<String> = p_toks.iter().map(|t| kucult(t)).collect();
            let eci = word_levenshtein(&g_lo, &p_lo);
            gold_words += gw;
            edits_cs += ecs;
            edits_ci += eci;
            if p_toks == g_toks {
                sent_exact_cs += 1;
            }
            if p_lo == g_lo {
                sent_exact_ci += 1;
            }
            if ex.ops.is_empty() {
                let st = ch_stats.entry("Clean").or_default();
                st.0 += 1;
                st.1 += usize::from(p_toks == g_toks);
                st.2 += gw;
                st.3 += eci;
                st.4 += ecs;
            } else {
                for ch in &ex.ops {
                    let name = match ch {
                        NoiseChannel::Deascii => "Deascii",
                        NoiseChannel::SpokenVerb => "Spoken",
                        NoiseChannel::Elongation => "Elong",
                        NoiseChannel::VowelDrop => "S5/VDrop",
                        NoiseChannel::Typo => "Typo",
                        NoiseChannel::CliticSplitMerge => "Split/Merge",
                        NoiseChannel::ProperCasingApostrophe => "Proper/Apos",
                    };
                    let st = ch_stats.entry(name).or_default();
                    st.0 += 1;
                    st.1 += usize::from(p_lo == g_lo);
                    st.2 += gw;
                    st.3 += eci;
                    st.4 += ecs;
                }
            }
        }
        if env::var("DEBUG_DEV_SPEED").ok().as_deref() == Some("1") {
            let no_typo_opts = NormalizeOptions {
                fix_typos: false,
                ..NormalizeOptions::default()
            };
            let fresh_az2 = Analyzer::new();
            let fresh_norm2 = Normalizer::with_model(&fresh_az2, Arc::clone(&model));
            let t_nt = Instant::now();
            for ex in &synth_examples {
                let _ = fresh_norm2.normalize_with(&ex.noisy, no_typo_opts);
            }
            let nt_tps = (norm_speed_toks as f64) / t_nt.elapsed().as_secs_f64().max(1e-9);
            println!(
                "  [SPEED] dev_fw2 fresh-Analyzer norm={norm_tps:.0} tok/s | no_typos={nt_tps:.0} tok/s"
            );
        }

        println!(
            "=== Dev Evaluation (FineWeb-2 dev_fw2, N={}, dedup_removed={}) ===",
            dev_lines.len(),
            dedup_removed,
        );
        println!(
            "  Deasciify 100% CI   : {:6.2}% ({}/{}) [no-circ {:6.2}%] | Clean-IV CS: {:6.2}% ({}/{}) [all-raw {:6.2}%] | Speed: {:.0} tok/s",
            100.0 * (deasc_100_ok as f64) / (deasc_100_tot.max(1) as f64),
            deasc_100_ok,
            deasc_100_tot,
            100.0 * (deasc_100_nc_ok as f64) / (deasc_100_tot.max(1) as f64),
            100.0 * (clean_iv_strict_ok as f64) / (clean_iv_strict_tot.max(1) as f64),
            clean_iv_strict_ok,
            clean_iv_strict_tot,
            100.0 * (clean_tok_ok as f64) / (clean_tok_tot.max(1) as f64),
            deasc_tps,
        );
        println!(
            "  Deasciify Mixed CI  : 50%={:6.2}% [nc {:6.2}%] | 25%={:6.2}% [nc {:6.2}%] | Partial={:6.2}% [nc {:6.2}%]",
            100.0 * (deasc_50_ok as f64) / (deasc_50_tot.max(1) as f64),
            100.0 * (deasc_50_nc_ok as f64) / (deasc_50_tot.max(1) as f64),
            100.0 * (deasc_25_ok as f64) / (deasc_25_tot.max(1) as f64),
            100.0 * (deasc_25_nc_ok as f64) / (deasc_25_tot.max(1) as f64),
            100.0 * (deasc_part_ok as f64) / (deasc_part_tot.max(1) as f64),
            100.0 * (deasc_part_nc_ok as f64) / (deasc_part_tot.max(1) as f64),
        );
        if foreign_tot > 0 {
            println!(
                "  Deasciify Foreign   : {:6.2}% ({}/{})",
                100.0 * (foreign_ok as f64) / (foreign_tot as f64),
                foreign_ok,
                foreign_tot,
            );
        }
        if oov_tot > 0 {
            println!(
                "  S2 OOV Char-Harmony : {:6.2}% ({}/{})",
                100.0 * (oov_ok as f64) / (oov_tot as f64),
                oov_ok,
                oov_tot,
            );
        }
        if norm_clean_tot > 0 {
            println!(
                "  Normalizer Clean-IV : {:6.2}% CS ({}/{})",
                100.0 * (norm_clean_ok as f64) / (norm_clean_tot as f64),
                norm_clean_ok,
                norm_clean_tot,
            );
        }
        if norm_oov_for_tot > 0 {
            println!(
                "  Norm Unprot OOV For : {:6.2}% CI ({}/{}) [outside S3]",
                100.0 * (norm_oov_for_ok as f64) / (norm_oov_for_tot as f64),
                norm_oov_for_ok,
                norm_oov_for_tot,
            );
        }
        if norm_deasc_100_tot > 0 {
            let norm_p = 100.0 * (norm_deasc_100_ok as f64) / (norm_deasc_100_tot as f64);
            let stand_p = 100.0 * (norm_deasc_standalone_ok as f64) / (norm_deasc_100_tot as f64);
            println!(
                "  Norm Pure Deascii   : {:6.2}% CI ({}/{}) vs Standalone {:6.2}% (delta {:+.2} pp)",
                norm_p,
                norm_deasc_100_ok,
                norm_deasc_100_tot,
                stand_p,
                norm_p - stand_p,
            );
        }
        println!(
            "  Normalizer 7-Ch Dev : 1-WER {:6.2}% CS / {:6.2}% CI | SentExact {:6.2}% CS / {:6.2}% CI | Fresh Speed: {:.0} tok/s",
            100.0 * (1.0 - (edits_cs as f64) / (gold_words.max(1) as f64)),
            100.0 * (1.0 - (edits_ci as f64) / (gold_words.max(1) as f64)),
            100.0 * (sent_exact_cs as f64) / (synth_n.max(1) as f64),
            100.0 * (sent_exact_ci as f64) / (synth_n.max(1) as f64),
            norm_tps,
        );
        for (cname, (sn, ex_ci, gw, eci, ecs)) in &ch_stats {
            println!(
                "    ch {:<12}: N={:<4} 1-WER {:6.2}% CS / {:6.2}% CI | SentExact {:6.2}%",
                cname,
                sn,
                100.0 * (1.0 - (*ecs as f64) / ((*gw).max(1) as f64)),
                100.0 * (1.0 - (*eci as f64) / ((*gw).max(1) as f64)),
                100.0 * (*ex_ci as f64) / ((*sn).max(1) as f64),
            );
        }
        if debug_dev {
            println!(
                "  [DEBUG] dev_fw2 Deasciify 100% miss breakdown: circ_only={} gold_not_strict={} not_in_cands={} s4_rank_miss={}",
                deasc_miss_circ, deasc_miss_gold_oov, deasc_miss_not_in_cands, deasc_miss_rank
            );
            println!("  [DEBUG] Sample dev_fw2 Deasciify S4 rank/cand misses (Strict gold):");
            for (inp, gold, pred, info) in &deasc_rank_errs {
                println!("    in={inp:?} gold={gold:?} pred={pred:?} :: {info}");
            }
            println!("  [DEBUG] Sample dev_fw2 Deasciify Clean-IV diffs:");
            for (gold, pred) in &clean_iv_errs {
                println!("    gold={gold:?} -> pred={pred:?}");
            }
            println!("  [DEBUG] Sample dev_fw2 S2 OOV errors:");
            for (inp, gold, pred) in &oov_errs {
                println!("    in={inp:?} gold={gold:?} pred={pred:?}");
            }
            if !norm_oov_for_errs.is_empty() {
                println!("  [DEBUG] Sample dev_fw2 Unprotected OOV Foreign-keep errors:");
                for (gold, pred) in &norm_oov_for_errs {
                    println!("    gold={gold:?} -> pred={pred:?}");
                }
            }
            if !norm_vs_stand_errs.is_empty() {
                println!("  [DEBUG] Sample dev_fw2 Norm Pure Deascii misses (Standalone OK):");
                for (inp, gold, pred) in &norm_vs_stand_errs {
                    println!("    in={inp:?} gold={gold:?} norm_pred={pred:?}");
                }
            }
        }
    }

    // 3. Clean formal preservation on TrMor2018 dev (b % 10 == 8 ONLY).
    if !trmor_dev_sents.is_empty() {
        let mut trmor_ok = 0usize;
        let mut trmor_tot = 0usize;
        let mut trmor_sent_ok = 0usize;
        let mut trmor_diffs: Vec<(String, String)> = Vec::new();
        let mut trmor_preds: Vec<String> = Vec::with_capacity(trmor_dev_sents.len());
        let t_trmor = Instant::now();
        for s in trmor_dev_sents {
            trmor_preds.push(norm.normalize(s));
        }
        let trmor_elapsed = t_trmor.elapsed().as_secs_f64().max(1e-9);
        for (s, out) in trmor_dev_sents.iter().zip(trmor_preds.iter()) {
            let g_toks: Vec<&str> = s.split_whitespace().collect();
            let p_toks: Vec<&str> = out.split_whitespace().collect();
            if g_toks == p_toks {
                trmor_sent_ok += 1;
                trmor_ok += g_toks.len();
                trmor_tot += g_toks.len();
            } else {
                let edits = word_levenshtein(&g_toks, &p_toks);
                trmor_ok += g_toks.len().saturating_sub(edits);
                trmor_tot += g_toks.len();
                if trmor_diffs.len() < 25 {
                    trmor_diffs.push((s.clone(), out.clone()));
                }
            }
        }
        let trmor_tps = (trmor_tot as f64) / trmor_elapsed;
        println!(
            "=== TrMor2018 Dev Clean Formal Preservation (b%10==8, N={} sents) ===",
            trmor_dev_sents.len()
        );
        println!(
            "  Token Preservation  : {:6.2}% ({}/{}) | Sent Exact: {:6.2}% ({}/{}) | Speed: {:.0} tok/s",
            100.0 * (trmor_ok as f64) / (trmor_tot.max(1) as f64),
            trmor_ok,
            trmor_tot,
            100.0 * (trmor_sent_ok as f64) / (trmor_dev_sents.len().max(1) as f64),
            trmor_sent_ok,
            trmor_dev_sents.len(),
            trmor_tps,
        );
        if env::var("DEBUG_DEV_ERRORS").ok().as_deref() == Some("1") {
            let mut tok_hist: BTreeMap<(String, String), usize> = BTreeMap::new();
            for (s, out) in trmor_dev_sents.iter().zip(trmor_preds.iter()) {
                let gt: Vec<&str> = s.split_whitespace().collect();
                let pt: Vec<&str> = out.split_whitespace().collect();
                if gt.len() == pt.len() {
                    for (&g, &p) in gt.iter().zip(pt.iter()) {
                        if g != p {
                            *tok_hist.entry((g.to_owned(), p.to_owned())).or_insert(0) += 1;
                        }
                    }
                } else {
                    *tok_hist
                        .entry((
                            "<LEN_DIFF>".to_owned(),
                            format!("{}->{}", gt.len(), pt.len()),
                        ))
                        .or_insert(0) += 1;
                }
            }
            let mut ranked_hist: Vec<((String, String), usize)> = tok_hist.into_iter().collect();
            ranked_hist.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            println!("  [DEBUG] Top-30 TrMor2018 dev b%10==8 token diffs:");
            for ((g, p), c) in ranked_hist.iter().take(30) {
                println!("    {:>4}x  {g:?} -> {p:?}", c);
            }
        }
    }

    if cfg.eval_spell_dev && !trmor_dev_sents.is_empty() {
        evaluate_spell_on_trmor_dev(cfg.seed, Arc::clone(&model), trmor_dev_sents)?;
    }

    Ok(())
}

fn spell_dev_damerau_ci(a: &str, b: &str) -> usize {
    let ac: Vec<char> = kucult(a).chars().collect();
    let bc: Vec<char> = kucult(b).chars().collect();
    let m = ac.len();
    let n = bc.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for (i, row) in dp.iter_mut().enumerate().take(m + 1) {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate().take(n + 1) {
        *cell = j;
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = usize::from(ac[i - 1] != bc[j - 1]);
            let mut best = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && ac[i - 1] == bc[j - 2] && ac[i - 2] == bc[j - 1] {
                best = best.min(dp[i - 2][j - 2] + 1);
            }
            dp[i][j] = best;
        }
    }
    dp[m][n]
}

fn spell_dev_q_neighbors(c: char) -> &'static [char] {
    match c {
        'q' => &['w', 'a'],
        'w' => &['q', 'e', 'a', 's'],
        'e' => &['w', 'r', 's', 'd'],
        'r' => &['e', 't', 'd', 'f'],
        't' => &['r', 'y', 'f', 'g'],
        'y' => &['t', 'u', 'g', 'h'],
        'u' => &['y', 'ı', 'h', 'j'],
        'ı' => &['u', 'o', 'j', 'k'],
        'o' => &['ı', 'p', 'k', 'l'],
        'p' => &['o', 'ğ', 'l', 'ş'],
        'ğ' => &['p', 'ü', 'ş', 'i'],
        'ü' => &['ğ', 'i'],
        'a' => &['q', 'w', 's', 'z'],
        's' => &['w', 'e', 'a', 'd', 'z', 'x'],
        'd' => &['e', 'r', 's', 'f', 'x', 'c'],
        'f' => &['r', 't', 'd', 'g', 'c', 'v'],
        'g' => &['t', 'y', 'f', 'h', 'v', 'b'],
        'h' => &['y', 'u', 'g', 'j', 'b', 'n'],
        'j' => &['u', 'ı', 'h', 'k', 'n', 'm'],
        'k' => &['ı', 'o', 'j', 'l', 'm', 'ö'],
        'l' => &['o', 'p', 'k', 'ş', 'ö', 'ç'],
        'ş' => &['p', 'ğ', 'l', 'i', 'ç'],
        'i' => &['ğ', 'ü', 'ş'],
        'z' => &['a', 's', 'x'],
        'x' => &['s', 'd', 'z', 'c'],
        'c' => &['d', 'f', 'x', 'v'],
        'v' => &['f', 'g', 'c', 'b'],
        'b' => &['g', 'h', 'v', 'n'],
        'n' => &['h', 'j', 'b', 'm'],
        'm' => &['j', 'k', 'n', 'ö'],
        'ö' => &['k', 'l', 'm', 'ç'],
        'ç' => &['l', 'ş', 'ö'],
        _ => &[],
    }
}

fn spell_dev_apply_one_edit(chars: &[char], rng: &mut Rng64) -> Option<Vec<char>> {
    const TR_ALPHA: [char; 29] = [
        'a', 'b', 'c', 'ç', 'd', 'e', 'f', 'g', 'ğ', 'h', 'ı', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
        'ö', 'p', 'r', 's', 'ş', 't', 'u', 'ü', 'v', 'y', 'z',
    ];
    if chars.len() < 3 {
        return None;
    }
    let op = rng.range(4);
    let mut out = chars.to_vec();
    match op {
        0 => {
            let idx = rng.range(out.len());
            if matches!(out[idx], '\'' | '’') {
                return None;
            }
            out.remove(idx);
        }
        1 => {
            let idx = rng.range(out.len() + 1);
            let ch = TR_ALPHA[rng.range(TR_ALPHA.len())];
            let ins = if idx == 0 && out[0].is_uppercase() {
                tr_upper_char(ch)
            } else {
                ch
            };
            out.insert(idx, ins);
        }
        2 => {
            let idx = rng.range(out.len());
            let orig = out[idx];
            if matches!(orig, '\'' | '’') {
                return None;
            }
            let ch = TR_ALPHA[rng.range(TR_ALPHA.len())];
            let rep = if orig.is_uppercase() {
                tr_upper_char(ch)
            } else {
                ch
            };
            if rep == orig {
                return None;
            }
            out[idx] = rep;
        }
        _ => {
            let idx = rng.range(out.len() - 1);
            if matches!(out[idx], '\'' | '’')
                || matches!(out[idx + 1], '\'' | '’')
                || out[idx] == out[idx + 1]
            {
                return None;
            }
            out.swap(idx, idx + 1);
        }
    }
    Some(out)
}

fn spell_dev_apply_q_sub(chars: &[char], rng: &mut Rng64) -> Option<Vec<char>> {
    let mut eligible: Vec<usize> = Vec::new();
    for (idx, &ch) in chars.iter().enumerate() {
        let lo = kucult(&ch.to_string()).chars().next().unwrap_or(ch);
        if !spell_dev_q_neighbors(lo).is_empty() {
            eligible.push(idx);
        }
    }
    if eligible.is_empty() {
        return None;
    }
    let idx = eligible[rng.range(eligible.len())];
    let orig = chars[idx];
    let lo = kucult(&orig.to_string()).chars().next().unwrap_or(orig);
    let nbs = spell_dev_q_neighbors(lo);
    let nb = nbs[rng.range(nbs.len())];
    let rep = if orig.is_uppercase() {
        tr_upper_char(nb)
    } else {
        nb
    };
    let mut out = chars.to_vec();
    out[idx] = rep;
    Some(out)
}

/// Evaluates `Normalizer::suggest` and `suggest_in_context` strictly on `TrMor2018` DEV
/// (`b % 10 == 8` ONLY, NEVER `b % 10 == 9` or `typos_4000.tsv`) with `CacheConfig::Disabled`.
fn evaluate_spell_on_trmor_dev(
    seed: u64,
    model: Arc<NormalizationModel>,
    trmor_dev_sents: &[String],
) -> Result<(), String> {
    let uncached = Analyzer::builder()
        .mode(AnalysisMode::Strict)
        .cache(CacheConfig::Disabled)
        .build()
        .map_err(|e| format!("build uncached analyzer: {e}"))?;
    let lex = CompiledLexicon::embedded();
    let is_tier2 = |w: &str| {
        uncached
            .analyze_with_mode(w, AnalysisMode::Strict)
            .iter()
            .any(|a| lex.root_tier(&a.root, a.pos) == 2)
    };

    struct DevPoolWord {
        word: String,
        left: String,
        right: String,
    }
    let mut pool: Vec<DevPoolWord> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for sent in trmor_dev_sents {
        let toks: Vec<&str> = sent.split_whitespace().collect();
        for (idx, &w) in toks.iter().enumerate() {
            let clen = w.chars().count();
            if !(4..=24).contains(&clen)
                || !w
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’'))
                || !is_tier2(w)
            {
                continue;
            }
            if seen.insert(w.to_owned()) {
                pool.push(DevPoolWord {
                    word: w.to_owned(),
                    left: if idx > 0 {
                        toks[idx - 1].to_owned()
                    } else {
                        String::new()
                    },
                    right: if idx + 1 < toks.len() {
                        toks[idx + 1].to_owned()
                    } else {
                        String::new()
                    },
                });
            }
        }
    }

    let mut rng = Rng64::new(seed ^ 0x5EED_59E1);
    rng.shuffle(&mut pool);

    let per_cat = 1_000usize;
    let mut cats: [(&'static str, Vec<(String, &DevPoolWord)>); 4] = [
        ("diacritic", Vec::with_capacity(per_cat)),
        ("edit1", Vec::with_capacity(per_cat)),
        ("qkey", Vec::with_capacity(per_cat)),
        ("edit2", Vec::with_capacity(per_cat)),
    ];

    for entry in &pool {
        let w = entry.word.as_str();
        if cats[0].1.len() < per_cat {
            let folded = fold_diacritics_keep_case(w);
            if folded != w && !is_tier2(&folded) {
                cats[0].1.push((folded, entry));
            }
        }
        if cats[1].1.len() < per_cat {
            let chars: Vec<char> = w.chars().collect();
            for _ in 0..8 {
                if let Some(m) = spell_dev_apply_one_edit(&chars, &mut rng) {
                    let s: String = m.into_iter().collect();
                    if s != w && !is_tier2(&s) && spell_dev_damerau_ci(&s, w) == 1 {
                        cats[1].1.push((s, entry));
                        break;
                    }
                }
            }
        }
        if cats[2].1.len() < per_cat {
            let chars: Vec<char> = w.chars().collect();
            for _ in 0..8 {
                if let Some(m) = spell_dev_apply_q_sub(&chars, &mut rng) {
                    let s: String = m.into_iter().collect();
                    if s != w && !is_tier2(&s) && spell_dev_damerau_ci(&s, w) == 1 {
                        cats[2].1.push((s, entry));
                        break;
                    }
                }
            }
        }
        if cats[3].1.len() < per_cat && w.chars().count() >= 6 && !w.contains(['\'', '’']) {
            let analyses = uncached.analyze_with_mode(w, AnalysisMode::Strict);
            if analyses
                .iter()
                .any(|a| !a.morphemes.is_empty() && a.root.chars().count() >= 3)
            {
                let chars: Vec<char> = w.chars().collect();
                let root_len = analyses
                    .iter()
                    .filter(|a| !a.morphemes.is_empty() && a.root.chars().count() >= 3)
                    .map(|a| a.root.chars().count())
                    .max()
                    .unwrap_or(chars.len() / 2)
                    .min(chars.len() - 2);
                for _ in 0..10 {
                    let (left, right) = chars.split_at(root_len);
                    let Some(lm) = spell_dev_apply_one_edit(left, &mut rng) else {
                        continue;
                    };
                    if lm == left {
                        continue;
                    }
                    let Some(rm) = (if right.len() >= 3 {
                        spell_dev_apply_one_edit(right, &mut rng)
                    } else {
                        spell_dev_apply_q_sub(right, &mut rng)
                    }) else {
                        continue;
                    };
                    if rm == right {
                        continue;
                    }
                    let mut comb = lm;
                    comb.extend(rm);
                    let s: String = comb.into_iter().collect();
                    if s != w && !is_tier2(&s) && spell_dev_damerau_ci(&s, w) == 2 {
                        cats[3].1.push((s, entry));
                        break;
                    }
                }
            }
        }
        if cats.iter().all(|(_, v)| v.len() >= per_cat) {
            break;
        }
    }

    let norm = Normalizer::with_model(&uncached, Arc::clone(&model));
    if env::var("DEBUG_SPELL_ORACLE").ok().as_deref() == Some("1") {
        println!("=== TrMor2018 Dev Spell Oracle Recall (pool=48) ===");
        for (cat_name, items) in &cats {
            let mut in_core = 0usize;
            let mut in_s0_miss = 0usize;
            for (typo, entry) in items {
                let gold_lo = kucult(&entry.word);
                let cands = uncached.suggest(typo, 48);
                if cands.iter().any(|c| kucult(&c.word) == gold_lo) {
                    in_core += 1;
                } else if model.unigram(&gold_lo).is_some() {
                    in_s0_miss += 1;
                }
            }
            println!(
                "  {cat_name:<10} oracle48={:6.2}% ({}/{}) | missed_but_in_S0={}",
                100.0 * (in_core as f64) / (items.len().max(1) as f64),
                in_core,
                items.len(),
                in_s0_miss,
            );
        }
    }
    for (mode_name, use_ctx) in [("isolated", false), ("context", true)] {
        println!("=== TrMor2018 Dev Spell Eval (b%10==8, uncached, mode={mode_name}) ===");
        let mut tot_n = 0usize;
        let mut tot_t1 = 0usize;
        let mut tot_t5 = 0usize;
        let mut all_us: Vec<f64> = Vec::with_capacity(per_cat * 4);
        let debug_spell = env::var("DEBUG_SPELL_DEV").ok().as_deref() == Some("1");
        for (cat_name, items) in &cats {
            let mut t1 = 0usize;
            let mut t5 = 0usize;
            let mut cat_us: Vec<f64> = Vec::with_capacity(items.len());
            let mut shown = 0usize;
            let mut miss_buckets: BTreeMap<&'static str, usize> = BTreeMap::new();
            for (typo, entry) in items {
                let gold_lo = kucult(&entry.word);
                let t0 = Instant::now();
                let preds = if use_ctx {
                    let mut ctx_toks: Vec<&str> = Vec::with_capacity(3);
                    if !entry.left.is_empty() {
                        ctx_toks.push(entry.left.as_str());
                    }
                    let target_idx = ctx_toks.len();
                    ctx_toks.push(typo.as_str());
                    if !entry.right.is_empty() {
                        ctx_toks.push(entry.right.as_str());
                    }
                    norm.suggest_in_context(&ctx_toks, target_idx, 5)
                } else {
                    norm.suggest(typo, 5)
                };
                let us = t0.elapsed().as_secs_f64() * 1_000_000.0;
                cat_us.push(us);
                all_us.push(us);
                let hit1 = preds.first().is_some_and(|p| kucult(&p.word) == gold_lo);
                let hit5 = preds.iter().any(|p| kucult(&p.word) == gold_lo);
                if hit1 {
                    t1 += 1;
                }
                if hit5 {
                    t5 += 1;
                }
                if debug_spell && !hit1 && use_ctx {
                    let gold_pos = preds.iter().position(|p| kucult(&p.word) == gold_lo);
                    if let (Some(p0), Some(gi)) = (preds.first(), gold_pos) {
                        let pg = &preds[gi];
                        let p0_len = p0.word.chars().count();
                        let pg_len = pg.word.chars().count();
                        let in_len = typo.chars().count();
                        let tag = if p0.distance + 0.01 < pg.distance {
                            "pred_d<gold_d"
                        } else if p0.distance > pg.distance + 0.01 {
                            "pred_d>gold_d"
                        } else if p0_len < in_len && pg_len >= in_len {
                            "eq_d_pred_shorter"
                        } else if p0_len > in_len && pg_len <= in_len {
                            "eq_d_pred_longer"
                        } else {
                            "eq_d_same_len"
                        };
                        *miss_buckets.entry(tag).or_insert(0) += 1;
                    } else if gold_pos.is_none() {
                        *miss_buckets.entry("not_in_top5").or_insert(0) += 1;
                    }
                    if shown < 8 {
                        shown += 1;
                        let ps: Vec<String> = preds
                            .iter()
                            .map(|p| format!("{}(d={:.2},s={:.2})", p.word, p.distance, p.score))
                            .collect();
                        println!(
                            "    [MISS {cat_name}] in={typo:?} gold={:?} ctx=({:?},{:?}) hit5={hit5} preds=[{}]",
                            entry.word,
                            entry.left,
                            entry.right,
                            ps.join(", ")
                        );
                    }
                }
            }
            cat_us.sort_by(f64::total_cmp);
            let p50 = cat_us.get(cat_us.len() / 2).copied().unwrap_or(0.0);
            let n = items.len().max(1);
            println!(
                "  {cat_name:<10} N={:<4} Top-1={:6.2}% Top-5={:6.2}% p50={:6.1}us",
                items.len(),
                100.0 * (t1 as f64) / (n as f64),
                100.0 * (t5 as f64) / (n as f64),
                p50,
            );
            if debug_spell && use_ctx && !miss_buckets.is_empty() {
                println!("    [MISS_BUCKETS {cat_name}] {:?}", miss_buckets);
            }
            tot_n += items.len();
            tot_t1 += t1;
            tot_t5 += t5;
        }
        all_us.sort_by(f64::total_cmp);
        let p50 = all_us.get(all_us.len() / 2).copied().unwrap_or(0.0);
        let p95 = all_us
            .get(((all_us.len() as f64) * 0.95) as usize)
            .copied()
            .unwrap_or(0.0);
        let mean = all_us.iter().sum::<f64>() / (all_us.len().max(1) as f64);
        println!(
            "  OVERALL    N={:<4} Top-1={:6.2}% Top-5={:6.2}% p50={:6.1}us p95={:6.1}us mean={:6.1}us",
            tot_n,
            100.0 * (tot_t1 as f64) / (tot_n.max(1) as f64),
            100.0 * (tot_t5 as f64) / (tot_n.max(1) as f64),
            p50,
            p95,
            mean,
        );
    }
    Ok(())
}

fn compile_and_seal(
    cfg: &TrainConfig,
    input: &Kkn1BuildInput,
    analyzer: &Analyzer,
    trmor_dev_sents: &[String],
) -> Result<(), String> {
    let bytes = build_kkn1_bytes(input).map_err(|e| format!("build_kkn1_bytes failed: {e}"))?;
    let hdr = verify_kkn1_bytes(&bytes).map_err(|e| format!("verify_kkn1_bytes failed: {e}"))?;

    if hdr.flags != 0 {
        return Err(format!(
            "expected flags=0 on trained KKN1, got 0x{:04x}",
            hdr.flags
        ));
    }
    if bytes.len() > MAX_KKN1_RAW_BYTES {
        return Err(format!(
            "norm.kkn1 raw size {} B exceeds budget {} B",
            bytes.len(),
            MAX_KKN1_RAW_BYTES
        ));
    }
    if let Some(parent) = cfg.output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    fs::write(&cfg.output_path, &bytes)
        .map_err(|e| format!("write {}: {e}", cfg.output_path.display()))?;

    let digest = hex_sha256(&sha256(&bytes));
    println!(
        "KKN1 SEALED: {} bytes={} flags=0x{:04x} uni={} bi={} char={} foreign={} brands={} deasc={}+{} skel={}/{} split={} merge={} norm={}+{} crc32=0x{:08x} sha256={}",
        cfg.output_path.display(),
        bytes.len(),
        hdr.flags,
        hdr.unigram_count,
        hdr.bigram_count,
        hdr.char_weight_count,
        hdr.foreign_keep_count,
        hdr.brand_count,
        hdr.deasc_dense_count,
        hdr.deasc_sparse_count,
        hdr.skeleton_count,
        hdr.skeleton_target_count,
        hdr.split_count,
        hdr.merge_count,
        hdr.norm_dense_count,
        hdr.norm_sparse_count,
        hdr.crc32,
        digest,
    );

    if cfg.write_manifest
        && let Some(ref mp) = cfg.manifest_path
    {
        let rel = cfg.output_path.to_string_lossy();
        let line = format!("{digest}  {rel}\n");
        fs::write(mp, line.as_bytes()).map_err(|e| format!("write {}: {e}", mp.display()))?;
        println!("NORM MANIFEST OK: {}", mp.display());
    }

    let model = Arc::new(
        NormalizationModel::from_vec(bytes).map_err(|e| format!("load compiled model: {e}"))?,
    );
    println!(
        "=== Binary Purge & Brand Integrity Check ===\n  S0[simdi]={} S0[aksam]={} S0[herşey]={} | S3[abd]={:?} S3[ab]={:?} S3[gs]={:?} S3[fb]={:?} S3[yök]={:?}",
        model.unigram("simdi").is_some(),
        model.unigram("aksam").is_some(),
        model.unigram("herşey").is_some(),
        model.canonical_brand("abd"),
        model.canonical_brand("ab"),
        model.canonical_brand("gs"),
        model.canonical_brand("fb"),
        model.canonical_brand("yök"),
    );
    print_quant_fidelity_report(input, &model);
    if cfg.dev_path.is_some() || !trmor_dev_sents.is_empty() {
        evaluate_on_dev_splits(
            cfg,
            analyzer,
            model,
            cfg.dev_path.as_deref(),
            trmor_dev_sents,
        )?;
    }
    Ok(())
}

// ============================================================================
// Section 8: CLI Driver
// ============================================================================

fn next_arg(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("missing argument for {flag}"))
}

fn parse_usize(val: &str, flag: &str) -> Result<usize, String> {
    val.parse::<usize>()
        .map_err(|e| format!("invalid {flag} '{val}': {e}"))
}

fn run_cli(args: &[String]) -> Result<ExitCode, String> {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!(
            "Usage: egit_norm [--train <train.txt>] [--dev <dev_fw2.txt>] [--trmor <trmor2018.train>] \
             [--work-dir <dir>] [--output <norm.kkn1>] [--manifest <NORM.sha256>] [--compile-only] \
             [--eval-dev-only] [--write-manifest] [--check-leakage <path>]"
        );
        return Ok(ExitCode::SUCCESS);
    }

    let mut cfg = TrainConfig::default();
    let mut check_leakage: Option<PathBuf> = None;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--train" => cfg.train_path = Some(PathBuf::from(next_arg(args, &mut i, "--train")?)),
            "--dev" => cfg.dev_path = Some(PathBuf::from(next_arg(args, &mut i, "--dev")?)),
            "--trmor" => cfg.trmor_path = Some(PathBuf::from(next_arg(args, &mut i, "--trmor")?)),
            "--work-dir" => cfg.work_dir = PathBuf::from(next_arg(args, &mut i, "--work-dir")?),
            "--output" => cfg.output_path = PathBuf::from(next_arg(args, &mut i, "--output")?),
            "--manifest" => {
                cfg.manifest_path = Some(PathBuf::from(next_arg(args, &mut i, "--manifest")?))
            }
            "--compile-only" => cfg.compile_only = true,
            "--resume-stage3" => cfg.resume_stage3 = true,
            "--eval-dev-only" => cfg.eval_dev_only = true,
            "--write-manifest" => cfg.write_manifest = true,
            "--check-leakage" => {
                check_leakage = Some(PathBuf::from(next_arg(args, &mut i, "--check-leakage")?))
            }
            "--seed" => {
                let raw = next_arg(args, &mut i, "--seed")?;
                cfg.seed = raw
                    .parse::<u64>()
                    .map_err(|e| format!("invalid --seed '{raw}': {e}"))?;
            }
            "--max-unigrams" => {
                cfg.max_unigrams =
                    parse_usize(&next_arg(args, &mut i, "--max-unigrams")?, "--max-unigrams")?
            }
            "--max-bigrams" => {
                cfg.max_bigrams =
                    parse_usize(&next_arg(args, &mut i, "--max-bigrams")?, "--max-bigrams")?
            }
            "--max-skeletons" => {
                cfg.max_skeletons = parse_usize(
                    &next_arg(args, &mut i, "--max-skeletons")?,
                    "--max-skeletons",
                )?
            }
            "--max-char-weights" => {
                cfg.max_char_weights = parse_usize(
                    &next_arg(args, &mut i, "--max-char-weights")?,
                    "--max-char-weights",
                )?
            }
            "--max-deasc-sparse" => {
                cfg.max_deasc_sparse = parse_usize(
                    &next_arg(args, &mut i, "--max-deasc-sparse")?,
                    "--max-deasc-sparse",
                )?
            }
            "--max-norm-sparse" => {
                cfg.max_norm_sparse = parse_usize(
                    &next_arg(args, &mut i, "--max-norm-sparse")?,
                    "--max-norm-sparse",
                )?
            }
            "--s2-words" => {
                cfg.s2_words = parse_usize(&next_arg(args, &mut i, "--s2-words")?, "--s2-words")?
            }
            "--s2-epochs" => {
                cfg.s2_epochs = parse_usize(&next_arg(args, &mut i, "--s2-epochs")?, "--s2-epochs")?
            }
            "--s4-sents" => {
                cfg.s4_sents = parse_usize(&next_arg(args, &mut i, "--s4-sents")?, "--s4-sents")?
            }
            "--s4-epochs" => {
                cfg.s4_epochs = parse_usize(&next_arg(args, &mut i, "--s4-epochs")?, "--s4-epochs")?
            }
            "--s7-sents" => {
                cfg.s7_sents = parse_usize(&next_arg(args, &mut i, "--s7-sents")?, "--s7-sents")?
            }
            "--s7-epochs" => {
                cfg.s7_epochs = parse_usize(&next_arg(args, &mut i, "--s7-epochs")?, "--s7-epochs")?
            }
            "--mira-c-s4" => {
                let raw = next_arg(args, &mut i, "--mira-c-s4")?;
                cfg.mira_c_s4 = raw
                    .parse::<f64>()
                    .map_err(|e| format!("invalid --mira-c-s4 '{raw}': {e}"))?;
            }
            "--mira-c-s7" => {
                let raw = next_arg(args, &mut i, "--mira-c-s7")?;
                cfg.mira_c_s7 = raw
                    .parse::<f64>()
                    .map_err(|e| format!("invalid --mira-c-s7 '{raw}': {e}"))?;
            }
            "--eval-spell-dev" => cfg.eval_spell_dev = true,
            "--dev-sents" => {
                cfg.dev_sents = parse_usize(&next_arg(args, &mut i, "--dev-sents")?, "--dev-sents")?
            }
            "--max-train-lines" => {
                cfg.max_train_lines = Some(parse_usize(
                    &next_arg(args, &mut i, "--max-train-lines")?,
                    "--max-train-lines",
                )?)
            }
            other => return Err(format!("unknown flag: {other}")),
        }
        i += 1;
    }

    if let Some(check_p) = check_leakage {
        reject_forbidden_corpus_path(&check_p)?;
        println!("ANTI-LEAKAGE OK: {}", check_p.display());
        return Ok(ExitCode::SUCCESS);
    }

    // Hard guards on all configured paths.
    if let Some(ref p) = cfg.train_path {
        reject_forbidden_corpus_path(p)?;
    }
    if let Some(ref p) = cfg.dev_path {
        reject_forbidden_corpus_path(p)?;
    }
    if let Some(ref p) = cfg.trmor_path {
        reject_forbidden_corpus_path(p)?;
    }
    reject_path_inside_repo(&cfg.work_dir)?;

    let analyzer = Analyzer::builder()
        .cache(CacheConfig::default())
        .build()
        .map_err(|e| format!("failed to build Analyzer: {e}"))?;

    let (trmor_train, trmor_dev) = match &cfg.trmor_path {
        Some(p) => read_trmor_sentences(p, !cfg.compile_only && !cfg.eval_dev_only, true)?,
        None => (Vec::new(), Vec::new()),
    };

    if cfg.eval_dev_only {
        let model = Arc::new(
            NormalizationModel::from_file(&cfg.output_path)
                .map_err(|e| format!("load {}: {e}", cfg.output_path.display()))?,
        );
        evaluate_on_dev_splits(&cfg, &analyzer, model, cfg.dev_path.as_deref(), &trmor_dev)?;
        return Ok(ExitCode::SUCCESS);
    }

    let raw_path = cfg.work_dir.join("norm_model.raw");
    if cfg.compile_only {
        let input = load_raw_intermediate(&raw_path)?;
        compile_and_seal(&cfg, &input, &analyzer, &trmor_dev)?;
        return Ok(ExitCode::SUCCESS);
    }

    let train_path = cfg
        .train_path
        .clone()
        .ok_or("--train <fineweb2/train.txt> is required for full training")?;

    fs::create_dir_all(&cfg.work_dir)
        .map_err(|e| format!("create_dir_all {}: {e}", cfg.work_dir.display()))?;

    let stage2_raw_path = cfg.work_dir.join("stage2.raw");
    let mut build_input = if cfg.resume_stage3 {
        eprintln!("[Pipeline] Resuming from {}", stage2_raw_path.display());
        load_raw_intermediate(&stage2_raw_path)?
    } else {
        // Stage 1: Streaming corpus statistics (S0, S1, S3, S5, S6).
        let s1 = run_stage1_streaming_stats(&cfg, &analyzer, &train_path, &trmor_train)?;
        eprintln!(
            "[Pipeline] corpus total: {} lines, {} tokens",
            s1.total_lines, s1.total_tokens
        );

        // Stage 2: S2 char-harmony averaged perceptron.
        let (char_transitions, char_weights) =
            train_s2_char_harmony(&cfg, &s1.word_counts, &s1.foreign_keep);

        // Build Stage-2 intermediate KKN1 in work_dir for zero-skew S4 training.
        let stage2_input = Kkn1BuildInput {
            flags: 0,
            char_schema_hash: CHAR_SCHEMA_HASH,
            deasc_schema_hash: DEASC_SCHEMA_HASH,
            norm_schema_hash: NORM_SCHEMA_HASH,
            uni_logp_min: s1.uni_logp_min,
            uni_logp_max: s1.uni_logp_max,
            bi_missing_penalty: DEFAULT_BI_MISSING_PENALTY,
            unigrams: s1.unigrams,
            bigrams: s1.bigrams,
            char_transitions,
            char_weights,
            foreign_keep: s1.foreign_keep,
            brands: s1.brands,
            deasc_dense: INIT_DEASC_DENSE.to_vec(),
            deasc_sparse: Vec::new(),
            consonant_skeletons: s1.consonant_skeletons,
            splits: s1.splits,
            merges: s1.merges,
            norm_dense: INIT_NORM_DENSE.to_vec(),
            norm_sparse: Vec::new(),
        };
        save_raw_intermediate(&stage2_raw_path, &stage2_input)?;
        eprintln!(
            "Saved Stage-2 intermediate to {}",
            stage2_raw_path.display()
        );
        stage2_input
    };
    build_input.deasc_schema_hash = DEASC_SCHEMA_HASH;
    build_input.norm_schema_hash = NORM_SCHEMA_HASH;
    build_input.deasc_dense = INIT_DEASC_DENSE.to_vec();
    build_input.deasc_sparse.clear();
    build_input.norm_dense = INIT_NORM_DENSE.to_vec();
    build_input.norm_sparse.clear();

    let stage2_bytes =
        build_kkn1_bytes(&build_input).map_err(|e| format!("stage2 build_kkn1_bytes: {e}"))?;
    fs::write(cfg.work_dir.join("stage2.kkn1"), &stage2_bytes)
        .map_err(|e| format!("write stage2.kkn1: {e}"))?;
    let stage2_model =
        NormalizationModel::from_vec(stage2_bytes).map_err(|e| format!("load stage2: {e}"))?;

    // Stage 3: S4 deasciifier structured MIRA/averaged perceptron.
    let s4_clean =
        sample_clean_sentences(&train_path, &trmor_train, cfg.s4_sents, cfg.seed ^ 0xA4)?;
    let (deasc_dense, deasc_sparse) =
        train_s4_deasciifier(&cfg, &analyzer, &stage2_model, &s4_clean)?;
    build_input.deasc_dense = deasc_dense;
    build_input.deasc_sparse = deasc_sparse;

    let stage3_bytes =
        build_kkn1_bytes(&build_input).map_err(|e| format!("stage3 build_kkn1_bytes: {e}"))?;
    fs::write(cfg.work_dir.join("stage3.kkn1"), &stage3_bytes)
        .map_err(|e| format!("write stage3.kkn1: {e}"))?;
    let stage3_model =
        NormalizationModel::from_vec(stage3_bytes).map_err(|e| format!("load stage3: {e}"))?;

    // Stage 4: S7 Semi-Markov span normalizer structured MIRA/averaged perceptron.
    let s7_clean =
        sample_clean_sentences(&train_path, &trmor_train, cfg.s7_sents, cfg.seed ^ 0xA7)?;
    let (norm_dense, norm_sparse) =
        train_s7_span_normalizer(&cfg, &analyzer, &stage3_model, &s7_clean)?;
    build_input.norm_dense = norm_dense;
    build_input.norm_sparse = norm_sparse;

    // Save unquantized intermediate outside git repo so --compile-only is 100% reproducible.
    save_raw_intermediate(&raw_path, &build_input)?;
    eprintln!("Saved unquantized intermediate to {}", raw_path.display());

    // Compile, verify, report quantization fidelity, and evaluate on dev splits.
    compile_and_seal(&cfg, &build_input, &analyzer, &trmor_dev)?;
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    match run_cli(&args) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("egit_norm error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn anti_leakage_guard_rejects_forbidden_paths_turkish_case_and_sha256() {
        let forbidden_paths = [
            "/home/user/.cache/kokek-deney/turkishtweets/data.txt",
            "/tmp/TURKİSHTWEETS/train.txt",
            "veri/ud/UD_Turkish-IMST-test.conllu",
            "veri/ud/İMST-dev.conllu",
            "veri/trmor/trmor2018.handtagged",
            "veri/trmor/HANDTAGGED_corpus.txt",
        ];
        for p in forbidden_paths {
            assert!(
                reject_forbidden_corpus_path(Path::new(p)).is_err(),
                "must reject forbidden path: {p}"
            );
        }

        assert!(
            reject_forbidden_corpus_path(Path::new("/tmp/fineweb2-tr/nonexistent_safe_train.txt"))
                .is_ok(),
            "safe FineWeb-2 path must pass"
        );

        assert!(
            reject_forbidden_sha256_hex(FORBIDDEN_TWEETS_SHA256, "test.txt").is_err(),
            "must reject #Turki$hTweets SHA-256"
        );
        assert!(
            reject_forbidden_sha256_hex(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "safe.txt"
            )
            .is_ok(),
            "unrelated SHA-256 must pass"
        );
    }

    #[test]
    fn synthetic_noise_generator_is_deterministic_preserves_clean_ratio_protected_and_all_7_channels()
     {
        let corpus = [
            "Bugün İstanbul'da çok güzel bir gün geçiriyoruz ve https://ornek.tr/test @kullanici #turkce :D",
            "İsmail Ankara'dan geliyorum diye mesaj attı ama biraz geç kalacak gibi görünüyor ;p",
            "Karşımda oturan arkadaşlarım çok heyecanlı konuşuyor ve yardımsever davranıyor <3",
            "Türkçede tabii ki her şey zamanla daha iyi olacak mı bilmiyorum.",
            "Ümraniye'de yağmur yağdı ama ev de çok sıcak değildi bugün.",
            "Öğrenciler kitaplarını okullarında dikkatlice okuyorlar ve yeni şeyler öğreniyorlar.",
            "Yarın akşam sinemaya gidiyoruz çünkü harika bir film gösterime giriyor.",
            "Başarı için düzenli çalışmak ve sabırlı olmak gerçekten çok önemlidir.",
        ];

        // 1. Determinism check across fixed seed.
        let a = generate_synthetic_example(corpus[0], 42);
        let b = generate_synthetic_example(corpus[0], 42);
        assert_eq!(a, b, "same sentence + seed must be deterministic");

        // 2. Clean preservation ratio (~30%, allow [20%, 42%] over 400 samples) + protected spans.
        let mut clean_count = 0usize;
        let mut seen_channels: BTreeSet<NoiseChannel> = BTreeSet::new();
        let total = 400usize;
        for idx in 0..total {
            let sent = corpus[idx % corpus.len()];
            let ex = generate_synthetic_example(sent, 20_261_201u64 + idx as u64);
            if ex.ops.is_empty() {
                assert_eq!(ex.noisy, ex.gold, "empty ops must leave sentence untouched");
                clean_count += 1;
            }
            for ch in &ex.ops {
                seen_channels.insert(*ch);
            }
            if sent.contains("https://ornek.tr/test") {
                assert!(ex.noisy.contains("https://ornek.tr/test"));
                assert!(ex.noisy.contains("@kullanici"));
                assert!(ex.noisy.contains("#turkce"));
                assert!(ex.noisy.contains(":D"));
            }
            if sent.contains(";p") {
                assert!(ex.noisy.contains(";p"));
            }
            if sent.contains("<3") {
                assert!(ex.noisy.contains("<3"));
            }
        }

        let clean_ratio = (clean_count as f64) / (total as f64);
        assert!(
            (0.20..=0.42).contains(&clean_ratio),
            "expected ~30% untouched clean sentences, got {:.1}%",
            clean_ratio * 100.0
        );

        let all_channels = [
            NoiseChannel::Deascii,
            NoiseChannel::SpokenVerb,
            NoiseChannel::Elongation,
            NoiseChannel::VowelDrop,
            NoiseChannel::Typo,
            NoiseChannel::CliticSplitMerge,
            NoiseChannel::ProperCasingApostrophe,
        ];
        for ch in all_channels {
            assert!(
                seen_channels.contains(&ch),
                "missing noise channel {ch:?} in generated examples: {seen_channels:?}"
            );
        }
    }

    #[test]
    fn kn_bigram_lift_and_casing_role_packing_respect_bounds() {
        let strong = compute_kn_bigram_lift(5_000, 8_000, 1_000, 500_000, 120, 0.005, 0.75);
        let weak = compute_kn_bigram_lift(1, 50_000, 50, 500_000, 2_000, 0.01, 0.75);
        assert!(strong.is_finite() && weak.is_finite());
        assert!(
            strong > 2.0,
            "strong collocation lift must be > 2.0, got {strong}"
        );
        assert!(
            weak < strong,
            "weak pair lift ({weak}) must be strictly below strong ({strong})"
        );
        assert!(
            (-6.0..=6.0).contains(&strong) && (-6.0..=6.0).contains(&weak),
            "KN lift must stay clamped in [-6.0, 6.0]"
        );

        let zero = compute_kn_bigram_lift(0, 0, 0, 0, 0, 1e-6, 0.75);
        assert!(zero.is_finite());

        let role_lower = pack_casing_role(950, 45, 5, CasingRole::FLAG_STOPWORD);
        assert!(role_lower.lower_bucket() <= 15);
        assert!(role_lower.title_bucket() <= 15);
        assert!(role_lower.upper_bucket() <= 15);
        assert!(role_lower.lower_bucket() >= 13);
        assert!(role_lower.is_stopword());
        assert!(!role_lower.is_apostrophe_proper());

        let role_proper = pack_casing_role(
            10,
            900,
            90,
            CasingRole::FLAG_APOSTROPHE_PROPER | CasingRole::FLAG_ASCII_CLEAN,
        );
        assert!(role_proper.title_bucket() >= 12);
        assert!(role_proper.title_bucket() > role_proper.lower_bucket());
        assert!(role_proper.is_apostrophe_proper());
        assert!(role_proper.is_ascii_clean());

        let role_zero = pack_casing_role(0, 0, 0, 0);
        assert_eq!(role_zero.raw(), 0);
    }

    #[test]
    fn trmor_reader_strictly_excludes_locked_test_split_b_mod_10_eq_9() {
        let tmp = env::temp_dir().join(format!("egit_norm_trmor_test_{}.txt", std::process::id()));
        let mut content = String::from("<DATA>\n<CORPUS id=\"0\" path=\"Train\">\n");
        for d in 0..10 {
            content.push_str(&format!(
                "<DOC id=\"0.{d}\">\n<S id=\"0.{d}.1\">\nkelime_{d}\tDUMMY\n</S>\n</DOC>\n"
            ));
        }
        fs::write(&tmp, content).expect("write temp trmor");
        let (tr, dv) = read_trmor_sentences(&tmp, true, true).expect("read trmor");
        let _ = fs::remove_file(&tmp);
        assert_eq!(tr.len(), 8);
        assert_eq!(dv, vec!["kelime_8".to_string()]);
        assert!(!tr.iter().any(|s| s.contains("kelime_9")));
        assert!(!dv.iter().any(|s| s.contains("kelime_9")));
    }

    #[test]
    fn raw_intermediate_kknr_roundtrip_preserves_exact_f32_weights() {
        let tmp = env::temp_dir().join(format!("egit_norm_kknr_{}.raw", std::process::id()));
        let mut input = Kkn1BuildInput::default();
        input.unigrams.push(UnigramInput {
            word: "ve".into(),
            logp: -3.25,
            casing_role: CasingRole::new(15, 1, 0, CasingRole::FLAG_STOPWORD).raw(),
        });
        input.bigrams.push(BigramInput {
            prev: "tabii".into(),
            curr: "ki".into(),
            lift: 3.125,
        });
        input.char_transitions[7] = -0.375;
        input.char_weights.push((42, 1.25));
        input.foreign_keep.push("laptop".into());
        input.brands.push(("openai".into(), "OpenAI".into()));
        input.deasc_dense = INIT_DEASC_DENSE.to_vec();
        input.deasc_sparse.push((101, -2.5));
        input
            .consonant_skeletons
            .push(("krsmd".into(), vec!["karşımda".into()]));
        input.splits.push(("tabiki".into(), "tabii ki".into()));
        input
            .merges
            .push(("yardım".into(), "sever".into(), "yardımsever".into()));
        input.norm_dense = INIT_NORM_DENSE.to_vec();
        input.norm_sparse.push((202, 1.75));

        save_raw_intermediate(&tmp, &input).expect("save raw");
        let loaded = load_raw_intermediate(&tmp).expect("load raw");
        let _ = fs::remove_file(&tmp);
        assert_eq!(loaded, input);
    }

    #[test]
    fn curly_apostrophe_normalization_and_ascii_web_noise_filter() {
        assert_eq!(
            normalize_curly_apostrophes("İstanbul’da Ahmet‘in Türkiye’ye"),
            "İstanbul'da Ahmet'in Türkiye'ye"
        );
        let analyzer = Analyzer::new();
        // Clean diacritic-bearing Turkish sentence is NEVER flagged as ASCII web noise.
        assert!(!is_ascii_folded_turkish_web_line(
            &analyzer,
            "Bugün İstanbul'da hava çok güzel değil mi?"
        ));
        // Clean ASCII-only English / neutral sentence is NOT flagged.
        assert!(!is_ascii_folded_turkish_web_line(
            &analyzer,
            "The quick brown fox jumps over the lazy dog"
        ));
        // ASCII-folded Turkish web sentence (`cok`, `guzel`, `degil`, `simdi`) IS flagged!
        assert!(is_ascii_folded_turkish_web_line(
            &analyzer,
            "Bugun hava cok guzel degil ama simdi biraz daha iyi"
        ));
    }

    #[test]
    fn deterministic_s6_split_sorting_before_cap() {
        let mut seeds = BTreeMap::new();
        seeds.insert("tabiki".to_string(), "tabii ki".to_string());
        let mut cands_a = vec![
            (500u32, "hergün".to_string(), "her gün".to_string()),
            (900u32, "herşey".to_string(), "her şey".to_string()),
            (700u32, "iyiki".to_string(), "iyi ki".to_string()),
            (700u32, "demekki".to_string(), "demek ki".to_string()),
        ];
        let mut cands_b = cands_a.clone();
        cands_b.reverse();

        let out_a = select_deterministic_s6_splits(&seeds, &mut cands_a, 4, |_, _| true);
        let out_b = select_deterministic_s6_splits(&seeds, &mut cands_b, 4, |_, _| true);
        assert_eq!(out_a, out_b, "S6 split cap must be order-independent");
        assert_eq!(out_a.len(), 4);
        assert!(
            out_a.contains_key("herşey"),
            "highest count must survive cap"
        );
        assert!(
            out_a.contains_key("demekki"),
            "tie-break by fused key asc must pick 'demekki' ahead of 'iyiki'"
        );
    }

    #[test]
    fn all_seven_noise_subchannels_coverage() {
        let analyzer = Analyzer::new();
        let mut rng = Rng64::new(987_654_321);

        // 1. Intra-word partial diacritic drop keeps >= 1 explicit Turkish diacritic intact.
        let part = fold_partial_diacritics_word("çalışıyorum", &mut rng)
            .expect("multi-diacritic word must produce partial fold");
        assert_ne!(part, "çalışıyorum");
        assert!(
            has_turkish_diacritic(&part),
            "partial diacritic fold must keep >= 1 explicit diacritic: {part:?}"
        );

        // 2. Typo noise covers voicing swaps AND insertions (in addition to del/trans/qkey).
        let mut saw_ins = false;
        let mut saw_voicing = false;
        for step in 0..200 {
            let mut trng = Rng64::new(1000 + step);
            if let Some(t) = apply_simple_typo_noise("kitaplar", &mut trng) {
                if t.chars().count() == "kitaplar".chars().count() + 1 {
                    saw_ins = true;
                }
                if t == "gitaplar" || t == "kidaplar" || t == "kitablar" {
                    saw_voicing = true;
                }
            }
        }
        assert!(saw_ins, "typo generator must emit single insertions");
        assert!(
            saw_voicing,
            "typo generator must emit Turkish voicing swaps"
        );

        // 3. BOS apostrophe & bare proper-noun lowercasing + fused 2-word OOV splits + curly normalization.
        let mut saw_bos_apos_proper_lower = false;
        let mut saw_bare_bos_proper_lower = false;
        let mut saw_oov_fuse = false;
        let mut saw_partial_sent = false;
        for step in 0..400 {
            let s1 = "İstanbul’da güneş çok güzel görünüyor arkadaşlar";
            let ex1 = generate_aligned_synthetic_example(s1, 50_000 + step, Some(&analyzer));
            if ex1.spans.iter().any(|sp| sp.gold_target == "İstanbul'da")
                && ex1.noisy_tokens.iter().any(|t| t == "istanbulda")
            {
                saw_bos_apos_proper_lower = true;
            }
            if ex1
                .noisy_tokens
                .iter()
                .zip(ex1.spans.iter())
                .any(|(nt, sp)| {
                    sp.src_end - sp.src_start == 1
                        && !sp.gold_target.contains(' ')
                        && nt != &sp.gold_target
                        && has_turkish_diacritic(nt)
                        && fold_diacritics_keep_case(nt)
                            == fold_diacritics_keep_case(&sp.gold_target)
                })
            {
                saw_partial_sent = true;
            }
            let s2 = "İstanbul çok güzel şehir bugün hava temiz görünüyor";
            let ex2 = generate_aligned_synthetic_example(s2, 80_000 + step, Some(&analyzer));
            if ex2.noisy_tokens.first().map(String::as_str) == Some("istanbul")
                && ex2.spans.first().map(|s| s.gold_target.as_str()) == Some("İstanbul")
            {
                saw_bare_bos_proper_lower = true;
            }
            if ex2
                .spans
                .iter()
                .any(|sp| sp.src_end == sp.src_start + 1 && sp.gold_target.contains(' '))
            {
                saw_oov_fuse = true;
            }
        }
        assert!(
            saw_bos_apos_proper_lower,
            "Channel 7 must lowercase BOS apostrophe proper nouns with ASCII apostrophe gold"
        );
        assert!(
            saw_bare_bos_proper_lower,
            "Channel 7 must independently lowercase bare BOS proper nouns"
        );
        assert!(
            saw_oov_fuse,
            "Channel 6A must fuse adjacent lowercase clean words into OOV 1->2 split targets"
        );
        assert!(
            saw_partial_sent,
            "Channel 1 must emit intra-word partial diacritic drops"
        );
    }

    #[test]
    fn stage1a_purges_strict_web_noise_and_clean_oov_retention_works() {
        let analyzer = Analyzer::new();
        let seed_split_keys: HashSet<&str> = SEED_TDK_SPLITS.iter().map(|&(k, _)| k).collect();
        let mut counts: HashMap<String, u64> = HashMap::new();
        counts.insert("herşey".into(), 10_000);
        counts.insert("simdi".into(), 1_000);
        counts.insert("şimdi".into(), 105_000);
        counts.insert("aksam".into(), 1_000);
        counts.insert("akşam".into(), 49_000);
        counts.insert("yas".into(), 1_000);
        counts.insert("yaş".into(), 20_500);
        counts.insert("kar".into(), 10_000);
        counts.insert("kâr".into(), 2_000);
        counts.insert("tur".into(), 10_000);
        counts.insert("tür".into(), 57_000);

        // `herşey` (checked before Strict), `simdi` (105x), and `aksam` (49x) MUST be purged.
        assert!(should_purge_web_noise_token(
            &analyzer,
            "herşey",
            10_000,
            false,
            false,
            &seed_split_keys,
            &counts
        ));
        assert!(should_purge_web_noise_token(
            &analyzer,
            "simdi",
            1_000,
            false,
            false,
            &seed_split_keys,
            &counts
        ));
        assert!(should_purge_web_noise_token(
            &analyzer,
            "aksam",
            1_000,
            false,
            false,
            &seed_split_keys,
            &counts
        ));
        // Real Turkish homographs (`yas`/`yaş` 20.5x, `kar`/`kâr` circumflex, `tur`/`tür` 5.7x) STAY.
        assert!(!should_purge_web_noise_token(
            &analyzer,
            "yas",
            1_000,
            false,
            false,
            &seed_split_keys,
            &counts
        ));
        assert!(!should_purge_web_noise_token(
            &analyzer,
            "kar",
            10_000,
            false,
            false,
            &seed_split_keys,
            &counts
        ));
        assert!(!should_purge_web_noise_token(
            &analyzer,
            "tur",
            10_000,
            false,
            false,
            &seed_split_keys,
            &counts
        ));

        // Clean OOV retention in `S4`/`S7` admits unprotected foreign/proper OOV & diacritic OOV,
        // while rejecting ASCII-folded web typos (`guzel` when `güzel` is in S0).
        let mut bi = Kkn1BuildInput::default();
        bi.unigrams.push(UnigramInput {
            word: "güzel".into(),
            logp: -4.0,
            casing_role: 0,
        });
        let bytes = build_kkn1_bytes(&bi).expect("build model");
        let model = NormalizationModel::from_vec(bytes).expect("load model");

        assert!(is_clean_turkish_gold_words_with_oov(
            &analyzer,
            &model,
            &["Krasic", "bugün", "güzel", "oynadı"],
            2,
        ));
        assert!(is_clean_turkish_gold_words_with_oov(
            &analyzer,
            &model,
            &["Twitter'da", "bugün", "güzel", "haber", "var"],
            2,
        ));
        assert!(is_clean_turkish_gold_words_with_oov(
            &analyzer,
            &model,
            &["Bugün", "panpişler", "güzel", "geldi"],
            2,
        ));
        assert!(!is_clean_turkish_gold_words_with_oov(
            &analyzer,
            &model,
            &["Bugün", "guzel", "hava", "var"],
            2,
        ));
        // Partially-diacriticized FineWeb-2 web typo (`geçmis` -> Flexible `geçmiş`) MUST be rejected!
        assert!(!is_clean_turkish_gold_words_with_oov(
            &analyzer,
            &model,
            &["Bugün", "geçmis", "güzel", "gün"],
            2,
        ));
    }
}
