//! Portfolio captures for `screens.rs --portfolio`: the main window's
//! screens and the agent approval window over fictional rules and links
//! (example.com, example.org and acme.example hosts; Work and Personal
//! profiles). Nothing here is read from the machine.
//! `scripts/dev/portfolio-screenshots.sh` renders, names and captions them.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui_kit::{AppContext as _, Context, HeadlessAppContext, Window};
use pwrroute_router::{
    AppType, Browser, DispatchId, DispatchRecord, Link, Matched, OpenerInfo, Outcome, Owner,
    Privacy, Source, Step, Timings,
};

use crate::app::{PwrRoute, Screen, Selection};
use crate::{
    activity, activity_actions, assets, build_info, default_browser, draws, fixtures, mcp,
    overview_model, rules_store, setup, wanted, win,
};

/// What a shot does to the window before it is drawn, as `screens.rs`'s
/// `shoot` takes it.
pub type Prepare = dyn Fn(&mut PwrRoute, &mut Window, &mut Context<'_, PwrRoute>);

const RULES: &str = r#"{
  "defaultBrowser": "Google Chrome",
  "defaultProfile": "Personal",
  "rewrites": [
    {
      "match": ["social.example.com/*", "m.social.example.com/*"],
      "actions": [{ "setHost": "reader.example.org" }]
    },
    {
      "match": "*",
      "actions": [{ "dropQuery": ["utm_*", "ref"] }]
    },
    {
      "match": "http://*.acme.example/*",
      "actions": [{ "setScheme": "https" }]
    }
  ],
  "rules": [
    {
      "match": "meet.acme.example/*",
      "browser": "Google Chrome",
      "profile": "Work"
    },
    {
      "match": ["tickets.acme.example/*", "git.acme.example/*"],
      "browser": "Google Chrome",
      "profile": "Work"
    },
    {
      "match": "*",
      "browser": "Firefox",
      "opener": ["com.apple.mail"]
    },
    {
      "match": ["news.example.org/*", "forum.example.org/*"],
      "browser": "Firefox",
      "private": true
    },
    {
      "match": ["localhost:*", "127.0.0.1:*", "*.localhost/*"],
      "browser": "Arc"
    },
    {
      "match": "bank.example.com/*",
      "browser": "Safari"
    },
    {
      "match": "shop.example.net/*",
      "browser": "Google Chrome",
      "profile": "Personal",
      "enabled": false
    }
  ]
}"#;

// Test a link's: both rewrites apply, then rule 3 (sent from Mail).
const SOCIAL: &str = "https://social.example.com/acme/status/1842?utm_source=mail&s=20";
const SLACK: (&str, &str) = ("Slack", "com.tinyspeck.slackmacgap");
const MAIL: (&str, &str) = ("Mail", "com.apple.mail");
const MESSAGES: (&str, &str) = ("Messages", "com.apple.MobileSMS");
const NOTES: (&str, &str) = ("Notes", "com.apple.Notes");

// The window as it stands while routing: the headless window cannot
// ask the OS who the default browser is.
fn dress(app: &mut PwrRoute, cx: &mut Context<'_, PwrRoute>) {
    // A contrived OS for the Rules strip's chip: PwrRoute is the
    // default, and nothing is ever asked of the real one.
    default_browser::install(
        default_browser::Os {
            status: std::rc::Rc::new(|| {
                Some(pwrroute_os::DefaultStatus {
                    is_default: true,
                    ..pwrroute_os::DefaultStatus::default()
                })
            }),
            set_default: std::rc::Rc::new(|| Ok(pwrroute_os::DefaultRequest::Prompted)),
            open_settings: std::rc::Rc::new(|| Ok(())),
            app_name: std::rc::Rc::new(|_| None),
        },
        cx,
    );
    app.overview.status = Some(overview_model::Status::routing());
    // A release line with this version only: the fixture's build, never
    // this checkout's commit, branch or path.
    let version = env!("CARGO_PKG_VERSION");
    app.build = build_info::BuildInfo {
        version: version.to_owned(),
        profile: "release",
        commit: None,
        subject: None,
        tag: Some(format!("v{version}")),
        branch: None,
        dirty: false,
        checkout: None,
        ..build_info::BuildInfo::fixture()
    };
}

fn rules() -> pwrroute_engine::RulesFile {
    let mut file: pwrroute_engine::RulesFile =
        serde_json::from_str(RULES).expect("the portfolio rules parse");
    file.rewrites[0]
        .examples
        .push(pwrroute_engine::RewriteExample {
            url: "https://social.example.com/acme/status/1842".into(),
            becomes: "https://reader.example.org/acme/status/1842".into(),
        });
    file.rules[0]
        .examples
        .push("https://meet.acme.example/abc-defg-hij".into());
    file.rules[1].examples.extend([
        "https://tickets.acme.example/browse/OPS-12".to_owned(),
        "https://git.acme.example/platform/router/pull/361".to_owned(),
    ]);
    file.rules[3]
        .examples
        .push("https://news.example.org/item?id=41".into());
    file
}

// A scratch path: a debounced save never reaches a real rules.json.
fn store(app: &mut PwrRoute, cx: &mut Context<'_, PwrRoute>) {
    app.store = rules_store::RulesStore::from_file(
        Some(std::env::temp_dir().join("pwrroute-screens-portfolio-rules.json")),
        rules(),
        true,
        Some(std::time::SystemTime::now()),
    );
    app.refresh(cx);
    app.run_tests(cx);
}

// A contrived scan: four browsers, Chrome with Personal and Work.
fn scan(app: &mut PwrRoute) {
    let found = |name: &str, bundle_id: &str, profiles: &[&str]| overview_model::Installed {
        name: name.into(),
        bundle_id: Some(bundle_id.into()),
        profiles: profiles.iter().map(|p| (*p).to_owned()).collect(),
        directories: (0..profiles.len())
            .map(|i| {
                if i == 0 {
                    "Default".to_owned()
                } else {
                    format!("Profile {i}")
                }
            })
            .collect(),
        hidden: false,
    };
    app.installed = vec![
        found("Google Chrome", "com.google.Chrome", &["Personal", "Work"]),
        found("Firefox", "org.mozilla.firefox", &[]),
        found("Safari", "com.apple.Safari", &[]),
        found("Arc", "company.thebrowser.Browser", &[]),
    ];
    app.browsers = app
        .installed
        .iter()
        .map(|app| activity_actions::BrowserChoice {
            name: app.name.clone(),
            profiles: app.profiles.clone(),
        })
        .collect();
}

// Fictional links, newest first, each routed as these rules would: the
// second ran a rewrite and rule 3, rule 4 kept its link's host only (a
// private rule's default), and PwrRoute's default took the one no rule
// chose (id 2).
fn records() -> Vec<DispatchRecord> {
    let now = std::time::SystemTime::now();
    let browser = |name: &str, profile: &str, private: bool, url: &str| Browser {
        name: name.into(),
        app_type: AppType::AppName,
        url: url.into(),
        profile: profile.into(),
        args: Vec::new(),
        open_in_background: None,
        private,
        privacy: pwrroute_engine::Privacy::Full,
    };
    let record = |id: u64,
                  secs_ago: u64,
                  url: &str,
                  from: (&str, &str),
                  rewrites: &[(usize, &str)],
                  by: Matched,
                  opened: Browser,
                  total_ms: u64| {
        let mut steps = vec![Step::Received { url: url.into() }];
        steps.extend(rewrites.iter().map(|(rule, url)| Step::Rewrite {
            rule: Some(*rule),
            url: (*url).into(),
        }));
        steps.push(Step::Matched { by });
        steps.push(Step::Browser {
            browser: opened.clone(),
        });
        steps.push(Step::Launched { dry_run: false });
        DispatchRecord {
            id: DispatchId(id),
            received_at: fixtures::ago(now, secs_ago),
            privacy: Privacy::Full,
            link: Link::new(url, Source::AppleEvent).with_opener(Some(OpenerInfo {
                name: from.0.into(),
                bundle_id: from.1.into(),
                ..OpenerInfo::default()
            })),
            forwarded: false,
            final_url: Some(opened.url.clone()),
            browser: Some(opened),
            steps,
            outcome: Outcome::Opened,
            timings: Timings {
                queue_us: 40,
                expand_us: 0,
                resolve_us: 600,
                launch_us: total_ms * 1_000 - 700,
                total_us: total_ms * 1_000,
            },
        }
    };
    let rule = |index| Matched::Rule { index };
    let tickets = "https://tickets.acme.example/browse/OPS-12";
    let social = "https://social.example.com/acme/status/1842?s=20";
    let reader = "https://reader.example.org/acme/status/1842?s=20";
    let local = "http://localhost:5173/library";
    let bank = "https://bank.example.com/accounts";
    let pull = "https://git.acme.example/platform/router/pull/361";
    let news = "https://news.example.org/item?id=41";
    let pricing = "https://www.example.com/pricing";
    let meet = "https://meet.acme.example/abc-defg-hij";
    vec![
        record(
            9,
            4,
            tickets,
            SLACK,
            &[],
            rule(1),
            browser("Google Chrome", "Work", false, tickets),
            4,
        ),
        record(
            8,
            21,
            social,
            MAIL,
            &[(0, reader)],
            rule(2),
            browser("Firefox", "", false, reader),
            6,
        ),
        record(
            7,
            2 * 60 + 56,
            local,
            ("Terminal", "com.apple.Terminal"),
            &[],
            rule(4),
            browser("Arc", "", false, local),
            3,
        ),
        record(
            6,
            6 * 60 + 12,
            bank,
            MESSAGES,
            &[],
            rule(5),
            browser("Safari", "", false, bank),
            5,
        ),
        record(
            5,
            11 * 60 + 6,
            pull,
            MAIL,
            &[],
            rule(1),
            browser("Google Chrome", "Work", false, pull),
            5,
        ),
        record(
            4,
            13 * 60 + 13,
            news,
            NOTES,
            &[],
            rule(3),
            browser("Firefox", "", true, news),
            4,
        )
        .reduced(Privacy::Host),
        record(
            2,
            14 * 60 + 58,
            pricing,
            MESSAGES,
            &[],
            Matched::Default {
                owner: Some(Owner::PwrRoute),
            },
            browser("Google Chrome", "Personal", false, pricing),
            4,
        ),
        record(
            1,
            18 * 60 + 20,
            meet,
            ("Calendar", "com.apple.iCal"),
            &[],
            rule(0),
            browser("Google Chrome", "Work", false, meet),
            7,
        ),
    ]
}

fn feed(app: &mut PwrRoute, cx: &mut Context<'_, PwrRoute>) {
    let records = records();
    activity::install_feed(activity::Feed::from_records(records.clone()), cx);
    app.activity.load(records);
}

fn expand(app: &mut PwrRoute, id: u64) {
    app.activity.expanded = Some(activity::RowKey {
        id: DispatchId(id),
        journaled: false,
    });
}

/// Draws the `pf-*` shots into `dir`: the main window's through `shoot`,
/// the approval window here.
pub fn shots(dir: &Path, shoot: &dyn Fn(&str, Option<PathBuf>, &Prepare)) {
    shoot("pf-rules", None, &|app, window, cx| {
        dress(app, cx);
        scan(app);
        feed(app, cx);
        store(app, cx);
        app.navigate(Screen::Rules, window, cx);
    });
    shoot("pf-rule-editor", None, &|app, window, cx| {
        dress(app, cx);
        scan(app);
        feed(app, cx);
        store(app, cx);
        app.navigate(Screen::Rules, window, cx);
        app.select(Selection::Handler(0), cx);
    });
    shoot("pf-test-link", None, &|app, window, cx| {
        dress(app, cx);
        scan(app);
        feed(app, cx);
        store(app, cx);
        app.test.url.set(SOCIAL);
        // Mail, found by bundle id: Activity's re-test fixes the list's order.
        app.test.opener = fixtures::OPENERS
            .iter()
            .position(|opener| opener.is_some_and(|o| o.bundle_id == MAIL.1))
            .expect("fixtures::OPENERS offers Mail");
        app.navigate(Screen::TestLink, window, cx);
    });
    shoot("pf-activity", None, &|app, window, cx| {
        dress(app, cx);
        scan(app);
        store(app, cx);
        feed(app, cx);
        expand(app, 8);
        app.navigate(Screen::Activity, window, cx);
    });
    shoot("pf-activity-no-rule", None, &|app, window, cx| {
        dress(app, cx);
        scan(app);
        store(app, cx);
        feed(app, cx);
        expand(app, 2);
        app.navigate(Screen::Activity, window, cx);
    });

    // The approval window (design: Agent Approval 1b), asking, at the size
    // `mcp.rs` opens it: a new client with every role on offer and the
    // least one chosen.
    if wanted("pf-approval") {
        let mut cx = HeadlessAppContext::with_platform(
            gpui_kit::platform::current_platform(true).text_system(),
            Arc::new(assets::Assets),
            gpui_kit::platform::current_headless_renderer,
        );
        cx.update(setup);
        // The answer stays open, so the window keeps asking.
        let (reply, _answer) = pwrroute_mcp::ApprovalReply::pair();
        let request = pwrroute_mcp::ApprovalRequest {
            id: "approval-portfolio".into(),
            client_name: "acme-agent".into(),
            client_title: Some("Acme Coding Agent".into()),
            client_version: "2.4.0".into(),
            roles: pwrroute_mcp::Role::ALL.to_vec(),
        };
        let handle = cx
            .open_window(win(480.0, 600.0), |window, cx| {
                cx.new(|cx| mcp::ApprovalWindow::new(request, reply, window, cx))
            })
            .expect("open a headless window");
        cx.allow_parking();
        for _ in 0..draws() {
            cx.run_until_parked();
            cx.update_window(handle.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .expect("draw");
            std::thread::sleep(Duration::from_millis(50));
        }
        let image = cx
            .capture_screenshot(handle.into())
            .expect("render with Metal");
        let path = dir.join("pf-approval.png");
        image.save(&path).expect("write the PNG");
        println!("{}", path.display());
    }
}
