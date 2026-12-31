use std::{sync::mpsc::{self, Receiver}, thread, time::Duration};
use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, RichText, Stroke, Vec2};
use serde::Deserialize;
use minecraft_rust::{Account, LauncherConfig, SavedServer, Store, StoreError, validate_server_address};

const BG: Color32 = Color32::from_rgb(10, 12, 19);
const PANEL: Color32 = Color32::from_rgb(17, 20, 31);
const PANEL_2: Color32 = Color32::from_rgb(23, 27, 41);
const PURPLE: Color32 = Color32::from_rgb(139, 92, 246);
const TEXT: Color32 = Color32::from_rgb(238, 240, 248);
const MUTED: Color32 = Color32::from_rgb(143, 151, 174);
const GREEN: Color32 = Color32::from_rgb(70, 205, 145);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page { Home, Accounts, Versions, Servers, Settings }

#[derive(Deserialize)]
struct FabricGameVersion {
    version: String,
    stable: bool,
}

struct Launcher {
    store: Option<Store>,
    account: Option<Account>,
    page: Page,
    email: String,
    password: String,
    username: String,
    login_mode: bool,
    notice: String,
    error: String,
    selected_version: String,
    available_versions: Vec<String>,
    version_rx: Receiver<Result<Vec<String>, String>>,
    version_status: String,
    version_received: bool,
    server_address: String,
    remember_hint: bool,
    config: LauncherConfig,
    server_name: String,
    install_rx: Receiver<Result<String, String>>,
    install_running: bool,
    install_status: String,
}

impl Launcher {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_theme(&cc.egui_ctx);
        let (store, error) = match Store::open_default() {
            Ok(store) => (Some(store), String::new()),
            Err(err) => (None, format!("تعذر فتح قاعدة البيانات: {err}")),
        };
        let config = LauncherConfig::load().unwrap_or_default();
        let (version_tx, version_rx) = mpsc::channel();
        let (install_tx, install_rx) = mpsc::channel();
        drop(install_tx);
        thread::spawn(move || {
            let result = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(10))
                .user_agent("Minecraft-Rust-Launcher/0.2")
                .build()
                .map_err(|error| error.to_string())
                .and_then(|client| {
                    client.get("https://meta.fabricmc.net/v2/versions/game")
                        .send()
                        .and_then(|response| response.error_for_status())
                        .map_err(|error| error.to_string())
                })
                .and_then(|response| response.json::<Vec<FabricGameVersion>>().map_err(|error| error.to_string()))
                .map(|items| items.into_iter()
                    .filter(|item| item.stable)
                    .map(|item| item.version)
                    .collect::<Vec<_>>());
            let _ = version_tx.send(result);
        });
        Self {
            store, account: None, page: Page::Home,
            email: String::new(), password: String::new(), username: String::new(),
            login_mode: true, notice: String::new(), error,
            selected_version: config.selected_version.clone(),
            available_versions: Vec::new(),
            version_rx,
            version_status: "جاري تحميل إصدارات Fabric المدعومة...".into(),
            version_received: false,
            server_address: String::new(), remember_hint: config.show_hints,
            config, server_name: String::new(),
            install_rx, install_running: false, install_status: "لم يبدأ التثبيت.".into(),
        }
    }

    fn refresh_version_catalog(&mut self) {
        if self.version_received { return; }
        match self.version_rx.try_recv() {
            Ok(Ok(versions)) if !versions.is_empty() => {
                if !versions.contains(&self.selected_version) {
                    self.selected_version = versions[0].clone();
                }
                self.version_status = format!("{} إصدار مستقر متاح عبر Fabric Meta", versions.len());
                self.available_versions = versions;
                self.version_received = true;
            }
            Ok(Ok(_)) => {
                self.version_status = "ما فيه إصدارات مستقرة متاحة حالياً.".into();
                self.version_received = true;
            }
            Ok(Err(error)) => {
                self.version_status = format!("تعذر تحميل القائمة: {error}");
                self.version_received = true;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.version_status = "انقطع الاتصال بخدمة إصدارات Fabric.".into();
                self.version_received = true;
            }
        }
    }

    fn start_install(&mut self) {
        if self.install_running { return; }
        if self.selected_version.is_empty() { self.error = "اختر إصدار Minecraft أولاً.".into(); return; }
        let version = self.selected_version.clone();
        let (tx, rx) = mpsc::channel();
        self.install_rx = rx;
        self.install_running = true;
        self.install_status = format!("جاري تثبيت Minecraft {version} وFabric...");
        self.error.clear();
        thread::spawn(move || {
            let result = LauncherConfig::game_directory()
                .map_err(|e| e.to_string())
                .and_then(|root| minecraft_rust::FabricInstaller::new(root).map_err(|e| e.to_string()))
                .and_then(|installer| installer.install(&version).map_err(|e| e.to_string()))
                .map(|result| format!("اكتمل تثبيت {} مع Fabric Loader {}. الملفات: {} مكتبة و{} أصل.", result.game_version, result.loader_version, result.downloaded_libraries, result.downloaded_assets));
            let _ = tx.send(result);
        });
    }

    fn save_config(&mut self) {
        self.config.show_hints = self.remember_hint;
        match self.config.validate().and_then(|_| self.config.save().map_err(|_| "تعذر حفظ الإعدادات")) {
            Ok(()) => self.notice = "تم حفظ الإعدادات محلياً.".into(),
            Err(error) => self.error = error.into(),
        }
    }

    fn add_server(&mut self) {
        self.error.clear();
        if self.server_name.trim().is_empty() { self.error = "اكتب اسماً للسيرفر.".into(); return; }
        if let Err(error) = validate_server_address(&self.server_address) { self.error = error.into(); return; }
        if self.config.servers.iter().any(|server| server.address.eq_ignore_ascii_case(self.server_address.trim())) {
            self.error = "السيرفر موجود بالقائمة.".into(); return;
        }
        self.config.servers.push(SavedServer { name: self.server_name.trim().to_owned(), address: self.server_address.trim().to_owned() });
        self.server_name.clear(); self.server_address.clear(); self.save_config();
    }

    fn authenticate(&mut self) {
        self.error.clear();
        self.notice.clear();
        let Some(store) = self.store.as_mut() else {
            self.error = "قاعدة البيانات غير متاحة. افحص صلاحيات مجلد AppData.".into();
            self.password.clear();
            return;
        };
        let result = if self.login_mode {
            store.login(&self.email, &mut self.password)
        } else {
            store.register(&self.email, &mut self.password, &self.username)
        };
        match result {
            Ok(account) => {
                self.account = Some(account);
                self.page = Page::Home;
                self.notice = if self.login_mode { "تم تسجيل الدخول محلياً.".into() } else { "تم إنشاء الحساب وحفظه محلياً.".into() };
                self.password.clear();
            }
            Err(err) => {
                self.error = friendly_error(&err);
                self.password.clear();
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.set_width(206.0);
        ui.vertical(|ui| {
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new("◈").size(30.0).color(PURPLE).strong());
                ui.vertical(|ui| {
                    ui.label(RichText::new("MINECRAFT").size(14.0).strong().color(TEXT));
                    ui.label(RichText::new("RUST EDITION").size(10.0).color(MUTED));
                });
            });
            ui.add_space(34.0);
            ui.label(RichText::new("  WORKSPACE").size(10.0).color(MUTED).strong());
            ui.add_space(10.0);
            for (page, icon, name) in [
                (Page::Home, "⌂", "الرئيسية"),
                (Page::Accounts, "◎", "الحساب"),
                (Page::Versions, "▣", "الإصدارات"),
                (Page::Servers, "⌁", "السيرفرات"),
                (Page::Settings, "⚙", "الإعدادات"),
            ] {
                let active = self.page == page;
                let fill = if active { Color32::from_rgb(48, 37, 76) } else { Color32::TRANSPARENT };
                let response = ui.add_sized([184.0, 43.0], egui::Button::new(
                    RichText::new(format!("   {icon}     {name}")).size(13.0).color(if active { TEXT } else { MUTED })
                ).fill(fill).stroke(if active { Stroke::new(1.0, Color32::from_rgb(91, 67, 145)) } else { Stroke::NONE }).corner_radius(10.0));
                if response.clicked() { self.page = page; }
                if active {
                    let rect = response.rect;
                    ui.painter().rect_filled(egui::Rect::from_min_size(rect.left_top(), Vec2::new(3.0, rect.height())), 2.0, PURPLE);
                }
                ui.add_space(4.0);
            }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.add_space(14.0);
                ui.label(RichText::new("  BUILD  •  0.3.0").size(10.0).color(MUTED));
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);
                let name = self.account.as_ref().map(|a| a.game_username.as_str()).unwrap_or("ضيف");
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(RichText::new("●").color(GREEN));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(name).color(TEXT).strong().size(12.0));
                        ui.label(RichText::new("Local profile").color(MUTED).size(10.0));
                    });
                });
            });
        });
    }

    fn topbar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(match self.page {
                Page::Home => "الرئيسية", Page::Accounts => "إدارة الحساب",
                Page::Versions => "إصدارات اللعبة", Page::Servers => "السيرفرات",
                Page::Settings => "الإعدادات",
            }).size(18.0).strong().color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("● OFFLINE MODE").size(10.0).strong().color(GREEN));
                ui.add_space(12.0);
                ui.label(RichText::new("WINDOWS").size(10.0).color(MUTED));
            });
        });
    }

    fn home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let t = ctx.animate_value_with_time(1, 1.0, 0.55);
        ui.add_space(18.0);
        let banner = egui::Frame::new().fill(Color32::from_rgb(31, 25, 52))
            .stroke(Stroke::new(1.0, Color32::from_rgb(75, 56, 117)))
            .corner_radius(18.0).inner_margin(egui::Margin::same(26));
        banner.show(ui, |ui| {
            ui.set_min_height(172.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("YOUR WORLD.").size(12.0).strong().color(Color32::from_rgb(184, 159, 255)));
                    ui.label(RichText::new("YOUR RULES.").size(31.0).strong().color(TEXT));
                    ui.add_space(5.0);
                    ui.label(RichText::new("Minecraft Java الأصلية مع طبقة تحسينات Rust").size(13.0).color(MUTED));
                    ui.add_space(17.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("◈").size(18.0).color(PURPLE));
                        ui.label(RichText::new(format!("Java Edition  •  {}", self.selected_version)).color(TEXT).size(12.0));
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size = 108.0 * (0.96 + 0.04 * t);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), size * 0.43, Color32::from_rgb(66, 45, 112));
                    ui.painter().circle_stroke(rect.center(), size * 0.43, Stroke::new(2.0, PURPLE));
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "◈", FontId::proportional(58.0), TEXT);
                });
            });
        });
        ui.add_space(20.0);
        ui.label(RichText::new("QUICK ACCESS").size(10.0).strong().color(MUTED));
        ui.add_space(10.0);
        ui.columns(3, |cols| {
            info_card(&mut cols[0], "إصدار Fabric", if self.selected_version.is_empty() { "جارٍ التحميل" } else { &self.selected_version }, "من قائمة Fabric الرسمية", "▣");
            info_card(&mut cols[1], "الحساب المحلي", self.account.as_ref().map(|a| a.game_username.as_str()).unwrap_or("غير مسجل"), "بيانات محفوظة على جهازك", "◎");
            info_card(&mut cols[2], "حالة المشروع", "قيد التطوير", "واجهة اللانشر لا تعني اكتمال اللعبة", "⚡");
        });
        ui.add_space(22.0);
        egui::Frame::new().fill(PANEL).corner_radius(14.0).inner_margin(18.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("▶").size(20.0).color(PURPLE));
                ui.vertical(|ui| {
                    ui.label(RichText::new("تشغيل Minecraft").size(15.0).strong().color(TEXT));
                    ui.label(RichText::new("اللعبة الأصلية تعمل عبر Java؛ تشغيلها من داخل اللانشر ما زال قيد التطوير.").size(11.0).color(MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled(false, egui::Button::new("اللعبة غير جاهزة").fill(Color32::from_rgb(47, 42, 60)));
                });
            });
        });
    }

    fn auth_screen(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            ui.label(RichText::new("◈").size(54.0).color(PURPLE));
            ui.label(RichText::new("MINECRAFT RUST").size(23.0).strong().color(TEXT));
            ui.label(RichText::new("LOCAL ACCOUNT • OFFLINE").size(10.0).color(MUTED));
            ui.add_space(24.0);
            egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, Color32::from_rgb(42, 46, 64)))
                .corner_radius(18.0).inner_margin(24.0).show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.label(RichText::new(if self.login_mode { "تسجيل الدخول" } else { "إنشاء حساب محلي" }).size(19.0).strong().color(TEXT));
                    ui.add_space(14.0);
                    field(ui, "البريد الإلكتروني", &mut self.email, "name@example.com", false);
                    field(ui, "كلمة المرور", &mut self.password, "12 حرفاً على الأقل", true);
                    if !self.login_mode {
                        field(ui, "اسم اللاعب داخل اللعبة", &mut self.username, "PlayerName", false);
                    }
                    ui.add_space(12.0);
                    if ui.add_sized([340.0, 42.0], egui::Button::new(RichText::new(if self.login_mode { "دخول" } else { "إنشاء الحساب" }).strong().color(Color32::WHITE)).fill(PURPLE).corner_radius(9.0)).clicked() {
                        self.authenticate();
                    }
                    ui.add_space(9.0);
                    if ui.button(RichText::new(if self.login_mode { "ما عندك حساب؟ أنشئ حساب" } else { "عندك حساب؟ سجل دخول" }).color(Color32::from_rgb(190, 169, 255))).clicked() {
                        self.login_mode = !self.login_mode;
                        self.error.clear();
                    }
                    if !self.error.is_empty() { ui.add_space(8.0); ui.label(RichText::new(&self.error).color(Color32::from_rgb(255, 115, 125)).size(11.0)); }
                    if !self.notice.is_empty() { ui.add_space(8.0); ui.label(RichText::new(&self.notice).color(GREEN).size(11.0)); }
                });
            ui.add_space(14.0);
            ui.label(RichText::new("الحساب محلي فقط ولا يسجّلك في خدمات Microsoft.").size(10.0).color(MUTED));
        });
    }
}

impl eframe::App for Launcher {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Ok(result) = self.install_rx.try_recv() {
            self.install_running = false;
            match result {
                Ok(message) => self.install_status = message,
                Err(error) => self.install_status = format!("فشل التثبيت: {error}"),
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ctx, |ui| {
            if self.account.is_none() {
                self.auth_screen(ui);
                return;
            }
            ui.horizontal_top(|ui| {
                egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| self.sidebar(ui));
                ui.add_space(18.0);
                ui.vertical(|ui| {
                    ui.set_min_width((ui.available_width()).max(450.0));
                    self.topbar(ui);
                    ui.add_space(18.0);
                    egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                        Page::Home => self.home(ui, ctx),
                        Page::Accounts => {
                            section_title(ui, "الحساب المحلي", "إدارة هويتك المحفوظة على هذا الجهاز");
                            if let Some(a) = &self.account {
                                info_card(ui, "اسم اللاعب", &a.game_username, "الاسم المحلي المحفوظ", "◎");
                                ui.add_space(8.0);
                                info_card(ui, "البريد", &a.email, "يستخدم لتسجيل الدخول المحلي", "✉");
                                ui.add_space(8.0);
                                if ui.button("تسجيل الخروج").clicked() { self.account = None; self.password.clear(); }
                            }
                        }
                        Page::Versions => {
                            section_title(ui, "إصدارات Fabric", "الإصدارات المستقرة المدعومة من Fabric فقط");
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("FABRIC ONLY").size(10.0).strong().color(GREEN));
                                ui.label(RichText::new(&self.version_status).size(11.0).color(MUTED));
                            });
                            ui.add_space(10.0);
                            egui::ComboBox::from_label("إصدار Minecraft")
                                .selected_text(if self.selected_version.is_empty() { "تحميل الإصدارات..." } else { &self.selected_version })
                                .show_ui(ui, |ui| {
                                    for version in &self.available_versions {
                                        ui.selectable_value(&mut self.selected_version, version.clone(), version);
                                    }
                                });
                            ui.label(RichText::new("القائمة تُجلب مباشرة من Fabric Meta، ولا نعرض إصدارات غير مدعومة أو خيارات Forge وNeoForge وQuilt.").color(MUTED).size(11.0));
                            ui.add_space(8.0);
                            ui.add_space(12.0);
                            if ui.add_enabled(!self.install_running && !self.selected_version.is_empty(), egui::Button::new(if self.install_running { "جاري التثبيت..." } else { "تثبيت Minecraft + Fabric" }).fill(PURPLE)).clicked() { self.start_install(); }
                            ui.label(RichText::new(&self.install_status).color(if self.install_status.starts_with("فشل") { Color32::from_rgb(255, 115, 125) } else { MUTED }).size(11.0));
                            ui.label(RichText::new("التثبيت ينزّل ملف اللعبة والمكتبات والأصول وملف Fabric Loader. تشغيل اللعبة يحتاج مرحلة إعداد وتشغيل Java لاحقاً.").color(MUTED).size(11.0));
                            if ui.button("حفظ الإصدار المحدد").clicked() {
                                self.config.selected_version = self.selected_version.clone();
                                self.save_config();
                            }
                        }
                        Page::Servers => {
                            section_title(ui, "السيرفرات", "إدارة قائمة السيرفرات المحفوظة محلياً");
                            ui.add_space(12.0);
                            ui.label(RichText::new("اسم السيرفر").color(MUTED));
                            ui.text_edit_singleline(&mut self.server_name);
                            ui.label(RichText::new("العنوان (host أو host:port)").color(MUTED));
                            ui.text_edit_singleline(&mut self.server_address);
                            if ui.button("إضافة للسيرفرات المحفوظة").clicked() { self.add_server(); }
                            ui.add_space(16.0);
                            for (index, server) in self.config.servers.clone().iter().enumerate() {
                                egui::Frame::new().fill(PANEL).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&server.name).strong().color(TEXT));
                                            ui.label(RichText::new(&server.address).color(MUTED).size(11.0));
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui.button("حذف").clicked() {
                                                self.config.servers.remove(index);
                                                self.save_config();
                                            }
                                            ui.add_enabled(false, egui::Button::new("اتصال"));
                                        });
                                    });
                                });
                                ui.add_space(6.0);
                            }
                            if self.config.servers.is_empty() { ui.label(RichText::new("ما أضفت أي سيرفر للحين.").color(MUTED)); }
                            ui.label(RichText::new("الاتصال الفعلي ما زال غير منفذ. Offline Mode ما يتجاوز مصادقة سيرفرات online-mode.").color(MUTED).size(11.0));
                        }
                        Page::Settings => {
                            section_title(ui, "الإعدادات", "ذاكرة Java ومسار التشغيل وتفضيلات اللانشر");
                            ui.add_space(12.0);
                            ui.checkbox(&mut self.remember_hint, "عرض تلميحات الواجهة");
                            ui.add_space(8.0);
                            ui.label(RichText::new("مسار Java (اتركه فارغاً لاستخدام java من PATH)").color(MUTED));
                            ui.text_edit_singleline(&mut self.config.java_path);
                            ui.add_space(8.0);
                            ui.label(RichText::new(format!("الحد الأدنى للذاكرة: {} MB", self.config.min_memory_mb)).color(TEXT));
                            ui.add(egui::Slider::new(&mut self.config.min_memory_mb, 512..=32768).step_by(256.0));
                            ui.label(RichText::new(format!("الحد الأقصى للذاكرة: {} MB", self.config.max_memory_mb)).color(TEXT));
                            ui.add(egui::Slider::new(&mut self.config.max_memory_mb, 512..=32768).step_by(256.0));
                            ui.add_space(12.0);
                            if ui.button("حفظ الإعدادات").clicked() { self.save_config(); }
                            ui.label(RichText::new("مجلد البيانات داخل AppData. كلمات المرور محمية بتجزئة Argon2id، لكن قاعدة البيانات ليست مشفرة بالكامل.").color(MUTED).size(11.0));
                        }
                    });
                    if !self.notice.is_empty() { ui.add_space(8.0); ui.label(RichText::new(&self.notice).color(GREEN).size(11.0)); }
                });
            });
        });
    }
}

fn configure_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals.dark_mode = true;
    style.visuals.window_fill = PANEL;
    style.visuals.panel_fill = BG;
    style.visuals.widgets.noninteractive.bg_fill = PANEL;
    style.visuals.widgets.inactive.bg_fill = PANEL_2;
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(53, 42, 82);
    style.visuals.widgets.active.bg_fill = PURPLE;
    style.visuals.selection.bg_fill = PURPLE;
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(12.0, 9.0);
    ctx.set_style(style);
}

fn section_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(22.0).strong().color(TEXT));
    ui.label(RichText::new(subtitle).size(12.0).color(MUTED));
}
fn field(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str, password: bool) {
    ui.label(RichText::new(label).size(11.0).color(MUTED));
    ui.add_sized([340.0, 38.0], egui::TextEdit::singleline(value).password(password).hint_text(hint));
    ui.add_space(8.0);
}
fn info_card(ui: &mut egui::Ui, title: &str, value: &str, subtitle: &str, icon: &str) {
    egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, Color32::from_rgb(35, 40, 57)))
        .corner_radius(CornerRadius::same(12)).inner_margin(14.0).show(ui, |ui| {
            ui.set_min_height(90.0);
            ui.label(RichText::new(icon).size(18.0).color(PURPLE));
            ui.label(RichText::new(title).size(11.0).color(MUTED));
            ui.label(RichText::new(value).size(16.0).strong().color(TEXT));
            ui.label(RichText::new(subtitle).size(10.0).color(MUTED));
        });
}
fn friendly_error(error: &StoreError) -> String {
    match error {
        StoreError::InvalidCredentials => "البريد أو كلمة المرور غير صحيحة.".into(),
        StoreError::EmailTaken => "هذا البريد مسجل مسبقاً.".into(),
        StoreError::InvalidUsername => "اسم اللاعب لازم يكون 3 إلى 16 حرفاً أو رقماً أو _.".into(),
        StoreError::InvalidEmail => "صيغة البريد الإلكتروني غير صحيحة.".into(),
        StoreError::WeakPassword => "كلمة المرور لازم تكون 12 حرفاً على الأقل.".into(),
        _ => format!("صار خطأ: {error}"),
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Minecraft Rust")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([900.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native("Minecraft Rust", options, Box::new(|cc| Ok(Box::new(Launcher::new(cc)))))
}
