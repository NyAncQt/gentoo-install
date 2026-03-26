use std::{
    collections::{HashSet, VecDeque},
    fs, io,
    process::Command,
};

use serde::{Deserialize, Serialize};

use crate::config::GentooConfig;
use crate::disk::{Disk, DiskPlanStep, ZfsPlanParams, plan_luks_root, plan_zfs_root};

const TIMEZONES: &[&str] = &[
    "UTC",
    "Europe/Istanbul",
    "America/New_York",
    "Asia/Tokyo",
    "Europe/Berlin",
];

const KEYMAPS: &[&str] = &["us", "tr", "de", "fr", "es"];

const DEFAULT_LOCALES: &[&str] = &[
    "en_US.UTF-8 UTF-8",
    "tr_TR.UTF-8 UTF-8",
    "de_DE.UTF-8 UTF-8",
    "fr_FR.UTF-8 UTF-8",
    "es_ES.UTF-8 UTF-8",
];

pub const MIRRORS: &[&str] = &[
    "https://mirror.yes.org/gentoo",
    "https://mirror.gentoo.org/gentoo",
    "https://mirror.rackspace.com/gentoo",
];

pub const ARCHITECTURE_OPTIONS: &[&str] = &["amd64", "x86"];

const HOSTNAME_SUGGESTIONS: &[&str] = &["gentoo", "gentoo-workstation", "gentoo-lab", "desktop"];

const EXTRA_PACKAGES: &[&str] = &[
    "Hyprland",
    "Mako",
    "Fastfetch",
    "Btop",
    "Cava",
    "Ghostt",
    "Waybar",
    "Eww",
];

const SWAP_SIZES: &[u32] = &[1, 2, 4, 8, 16, 32, 64];

const DEFAULT_ZFS_POOL: &str = "rpool";
const DEFAULT_ZFS_ROOT_DATASET: &str = "rpool/ROOT/default";
const DEFAULT_ZFS_HOME_DATASET: &str = "rpool/home";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallProfile {
    Minimal,
    Desktop,
    Server,
    Gaming,
}

const INSTALL_PROFILES: [InstallProfile; 4] = [
    InstallProfile::Minimal,
    InstallProfile::Desktop,
    InstallProfile::Server,
    InstallProfile::Gaming,
];

impl InstallProfile {
    pub fn all() -> &'static [InstallProfile] {
        &INSTALL_PROFILES
    }

    pub fn label(&self) -> &'static str {
        match self {
            InstallProfile::Minimal => "Minimal",
            InstallProfile::Desktop => "Desktop",
            InstallProfile::Server => "Server",
            InstallProfile::Gaming => "Gaming",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            InstallProfile::Minimal => "Lean base with minimal extras.",
            InstallProfile::Desktop => "Hyprland + Wayland and GUI tooling.",
            InstallProfile::Server => "Server utilities with SSH.",
            InstallProfile::Gaming => "Gaming tools with Wayland + overlays.",
        }
    }

    pub fn packages(&self) -> &'static [&'static str] {
        match self {
            InstallProfile::Minimal => &[],
            InstallProfile::Desktop => &["Hyprland", "Waybar", "Eww"],
            InstallProfile::Server => &["Btop", "Fastfetch"],
            InstallProfile::Gaming => &["Ghostt", "Hyprland", "Waybar"],
        }
    }

    pub fn use_flags(&self) -> &'static str {
        match self {
            InstallProfile::Minimal => "",
            InstallProfile::Desktop => "X wayland elogind",
            InstallProfile::Server => "server minimal",
            InstallProfile::Gaming => "X wayland opengl",
        }
    }

    pub fn enable_ssh(&self) -> bool {
        matches!(
            self,
            InstallProfile::Desktop | InstallProfile::Server | InstallProfile::Gaming
        )
    }

    pub fn swap_enabled(&self) -> bool {
        match self {
            InstallProfile::Minimal => false,
            _ => true,
        }
    }

    pub fn kernel_choice(&self) -> KernelChoice {
        match self {
            InstallProfile::Server => KernelChoice::Source,
            _ => KernelChoice::Binary,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Disk,
    System,
    Gentoo,
    Packages,
    Review,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filesystem {
    Btrfs,
    Zfs,
    Ext4,
    Xfs,
}

impl Filesystem {
    pub fn as_str(&self) -> &'static str {
        match self {
            Filesystem::Btrfs => "BTRFS",
            Filesystem::Zfs => "ZFS",
            Filesystem::Ext4 => "EXT4",
            Filesystem::Xfs => "XFS",
        }
    }

    fn next(self) -> Self {
        match self {
            Filesystem::Btrfs => Filesystem::Zfs,
            Filesystem::Zfs => Filesystem::Ext4,
            Filesystem::Ext4 => Filesystem::Xfs,
            Filesystem::Xfs => Filesystem::Btrfs,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortageMethod {
    Git,
    Rsync,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KernelChoice {
    Binary,
    Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetworkMode {
    Dhcp,
    Static,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartitionMode {
    FullDisk,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BootloaderChoice {
    Grub,
    Limine,
}

impl BootloaderChoice {
    fn cycle(self) -> Self {
        match self {
            BootloaderChoice::Grub => BootloaderChoice::Limine,
            BootloaderChoice::Limine => BootloaderChoice::Grub,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            BootloaderChoice::Grub => "GRUB",
            BootloaderChoice::Limine => "Limine",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    Disk,
    PartitionMode,
    CreateEfi,
    Filesystem,
    SwapEnable,
    SwapSize,
    Luks,
    LuksPassword,
    ZfsSnapshots,
    ZfsCompression,
    ZfsPool,
    ZfsRootDataset,
    ZfsHomeDataset,
    Hostname,
    Timezone,
    Keymap,
    Locale(usize),
    DefaultLocale,
    RootPassword,
    UserName,
    UserPassword,
    NetworkMode,
    NetworkInterface,
    IpAddress,
    Gateway,
    Nameserver,
    SshEnabled,
    SshKeys,
    PortageMethod,
    PortageHistory,
    Mirror,
    Architecture,
    Unstable,
    Binpkg,
    Bootloader,
    Package(usize),
    KernelChoice,
    InstallProfile(InstallProfile),
    AddPackage,
}

#[derive(Clone)]
pub struct SelectableOption {
    pub label: String,
    pub selected: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InstallerOptions {
    pub dry_run: bool,
    pub partition_mode: PartitionMode,
    pub create_efi: bool,
    pub filesystem: Filesystem,
    pub swap_enabled: bool,
    pub swap_size_gb: u32,
    pub luks: bool,
    #[serde(skip)]
    pub luks_password: String,
    pub hostname: String,
    pub timezone: String,
    pub keymap: String,
    pub default_locale: String,
    pub use_flags: String,
    pub network_mode: NetworkMode,
    pub network_interface: String,
    pub ip_address: String,
    pub gateway: String,
    pub nameserver: String,
    pub ssh_enabled: bool,
    pub ssh_keys: String,
    pub portage_method: PortageMethod,
    pub portage_full_history: bool,
    pub mirror: String,
    pub architecture: String,
    pub unstable: bool,
    pub binpkg: bool,
    pub bootloader: BootloaderChoice,
    pub kernel_choice: KernelChoice,
    pub zfs_pool: String,
    pub zfs_root_dataset: String,
    pub zfs_home_dataset: String,
    pub zfs_snapshots_enabled: bool,
    pub zfs_compression: bool,
    pub selected_profile: InstallProfile,
    #[serde(skip)]
    pub root_password: String,
    pub user_name: String,
    #[serde(skip)]
    pub user_password: String,
}

impl Default for InstallerOptions {
    fn default() -> Self {
        Self {
            dry_run: true,
            partition_mode: PartitionMode::FullDisk,
            create_efi: true,
            filesystem: Filesystem::Btrfs,
            swap_enabled: true,
            swap_size_gb: 4,
            luks: false,
            luks_password: String::new(),
            hostname: HOSTNAME_SUGGESTIONS[0].into(),
            timezone: TIMEZONES[0].into(),
            keymap: KEYMAPS[0].into(),
            default_locale: DEFAULT_LOCALES[0].into(),
            use_flags: String::new(),
            network_mode: NetworkMode::Dhcp,
            network_interface: "eth0".into(),
            ip_address: String::new(),
            gateway: String::new(),
            nameserver: String::new(),
            ssh_enabled: false,
            ssh_keys: String::new(),
            portage_method: PortageMethod::Rsync,
            portage_full_history: false,
            mirror: MIRRORS[0].into(),
            architecture: ARCHITECTURE_OPTIONS[0].into(),
            unstable: false,
            binpkg: false,
            bootloader: BootloaderChoice::Grub,
            kernel_choice: KernelChoice::Binary,
            zfs_pool: DEFAULT_ZFS_POOL.into(),
            zfs_root_dataset: DEFAULT_ZFS_ROOT_DATASET.into(),
            zfs_home_dataset: DEFAULT_ZFS_HOME_DATASET.into(),
            zfs_snapshots_enabled: true,
            zfs_compression: true,
            selected_profile: InstallProfile::Minimal,
            root_password: String::new(),
            user_name: "gentoo".into(),
            user_password: String::new(),
        }
    }
}

pub struct CommandPlanStep {
    pub description: String,
    pub command: Option<String>,
}

#[derive(Debug, Clone)]
pub enum InputMode {
    Normal,
    Editing(Field),
}

// App state and installer command planning were previously defined in main.rs (roughly lines 218-1110).
pub struct App {
    pub disks: Vec<Disk>,
    pub selected_disk: usize,
    pub screen: Screen,
    pub selected_field: usize,
    pub input_mode: InputMode,
    pub input_buffer: String,
    pub options: InstallerOptions,
    pub locale_choices: Vec<SelectableOption>,
    pub package_choices: Vec<SelectableOption>,
    pub status: VecDeque<String>,
    pub confirm_wipe: bool,
    pub saved: bool,
    pub should_quit: bool,
    pub selected_profile: InstallProfile,
}

impl App {
    pub fn new(dry_run: bool, config: Option<GentooConfig>) -> io::Result<Self> {
        let mut disks = Self::detect_disks();
        if disks.is_empty() {
            disks.push(Disk {
                path: "/dev/sda".into(),
                size: "unknown".into(),
                model: None,
                has_partitions: false,
                mountpoints: Vec::new(),
            });
        }
        let config_ref = config.as_ref();
        let mut options = config_ref
            .map(|cfg| cfg.options.clone())
            .unwrap_or_else(InstallerOptions::default);
        options.dry_run = dry_run;
        let mut locale_choices = DEFAULT_LOCALES
            .iter()
            .map(|label| SelectableOption {
                label: label.to_string(),
                selected: label.starts_with("en_US"),
            })
            .collect::<Vec<_>>();
        if let Some(cfg) = config_ref {
            if !cfg.locales.is_empty() {
                let locale_set: HashSet<_> = cfg.locales.iter().cloned().collect();
                for choice in &mut locale_choices {
                    choice.selected = locale_set.contains(&choice.label);
                }
            }
        }
        let mut package_choices = EXTRA_PACKAGES
            .iter()
            .map(|label| SelectableOption {
                label: label.to_string(),
                selected: true,
            })
            .collect::<Vec<_>>();
        if let Some(cfg) = config_ref {
            let package_set: HashSet<_> = cfg.packages.iter().cloned().collect();
            for choice in &mut package_choices {
                choice.selected = package_set.contains(&choice.label);
            }
            for pkg in &cfg.packages {
                if !package_choices.iter().any(|choice| choice.label == *pkg) {
                    package_choices.push(SelectableOption {
                        label: pkg.clone(),
                        selected: true,
                    });
                }
            }
        }
        let mut status = VecDeque::new();
        status.push_back("Use arrows, Enter, and Space to navigate the menus.".into());
        status.push_back("Press Tab/Right to continue, S=save, C=commit dry-run commands".into());
        if config_ref.is_some() {
            status.push_back("Loaded configuration; review options before installing.".into());
        }
        if let Some(disk) = disks.get(0) {
            if disk.is_used() {
                status.push_back(format!(
                    "Warning: {} has existing partitions or mountpoints.",
                    disk.path
                ));
            }
        }
        let selected_profile = options.selected_profile;
        Ok(Self {
            disks,
            selected_disk: 0,
            screen: Screen::Disk,
            selected_field: 0,
            input_mode: InputMode::Normal,
            input_buffer: String::new(),
            options,
            locale_choices,
            package_choices,
            status,
            confirm_wipe: false,
            saved: false,
            should_quit: false,
            selected_profile,
        })
    }

    fn detect_disks() -> Vec<Disk> {
        crate::disk::detect_disks()
    }

    pub fn selected_disk_info(&self) -> Option<&Disk> {
        self.disks.get(self.selected_disk)
    }

    fn target_disk_has_existing_data(&self) -> bool {
        self.options.partition_mode == PartitionMode::FullDisk
            && self
                .selected_disk_info()
                .map(|disk| disk.is_used())
                .unwrap_or(false)
    }

    pub fn status_line(&self) -> String {
        let mut parts = vec![format!(
            "Mode: {}",
            if self.options.dry_run {
                "Dry run"
            } else {
                "Real install"
            }
        )];
        parts.push(format!("Screen: {:?}", self.screen));
        if self.saved {
            parts.push("gentoo.conf saved".into());
        }
        if self.confirm_wipe {
            parts.push("CONFIRM WIPE pending (press C again)".into());
        }
        parts.join(" | ")
    }

    pub fn current_fields(&self) -> Vec<Field> {
        match self.screen {
            Screen::Disk => {
                let mut fields = vec![
                    Field::Disk,
                    Field::PartitionMode,
                    Field::CreateEfi,
                    Field::Filesystem,
                    Field::SwapEnable,
                    Field::SwapSize,
                    Field::Luks,
                ];
                fields.push(Field::LuksPassword);
                if self.options.filesystem == Filesystem::Zfs {
                    fields.extend([
                        Field::ZfsSnapshots,
                        Field::ZfsCompression,
                        Field::ZfsPool,
                        Field::ZfsRootDataset,
                        Field::ZfsHomeDataset,
                    ]);
                }
                fields
            }
            Screen::System => {
                let mut fields = vec![
                    Field::Hostname,
                    Field::Timezone,
                    Field::Keymap,
                    Field::DefaultLocale,
                    Field::RootPassword,
                    Field::UserName,
                    Field::UserPassword,
                    Field::NetworkMode,
                    Field::NetworkInterface,
                    Field::IpAddress,
                    Field::Gateway,
                    Field::Nameserver,
                    Field::SshEnabled,
                    Field::SshKeys,
                    Field::RootPassword,
                    Field::UserName,
                    Field::UserPassword,
                ];
                for i in 0..self.locale_choices.len() {
                    fields.insert(3 + i, Field::Locale(i));
                }
                fields
            }
            Screen::Gentoo => vec![
                Field::PortageMethod,
                Field::PortageHistory,
                Field::Mirror,
                Field::Architecture,
                Field::Unstable,
                Field::Binpkg,
                Field::Bootloader,
                Field::KernelChoice,
            ],
            Screen::Packages => {
                let mut fields = InstallProfile::all()
                    .iter()
                    .map(|profile| Field::InstallProfile(*profile))
                    .collect::<Vec<_>>();
                fields.extend((0..self.package_choices.len()).map(Field::Package));
                fields.push(Field::AddPackage);
                fields
            }
            Screen::Review | Screen::Help => Vec::new(),
        }
    }

    fn clamp_selected_field(&mut self) {
        let len = self.current_fields().len();
        if len == 0 {
            self.selected_field = 0;
            return;
        }
        if self.selected_field >= len {
            self.selected_field = len - 1;
        }
    }

    pub fn set_screen(&mut self, screen: Screen) {
        self.screen = screen;
        self.selected_field = 0;
        self.input_mode = InputMode::Normal;
        self.confirm_wipe = false;
        self.clamp_selected_field();
    }

    pub fn current_field(&self) -> Option<Field> {
        self.current_fields().get(self.selected_field).cloned()
    }

    pub fn cycle_field(&mut self, delta: isize) {
        let len = self.current_fields().len();
        if len == 0 {
            self.selected_field = 0;
            return;
        }
        let next = (self.selected_field as isize + delta).rem_euclid(len as isize);
        self.selected_field = next as usize;
    }

    pub fn toggle_field(&mut self, field: &Field) {
        match field {
            Field::Disk => {
                self.selected_disk = (self.selected_disk + 1) % self.disks.len().max(1);
                self.saved = false;
            }
            Field::PartitionMode => {
                self.options.partition_mode = match self.options.partition_mode {
                    PartitionMode::FullDisk => PartitionMode::Custom,
                    PartitionMode::Custom => PartitionMode::FullDisk,
                };
            }
            Field::CreateEfi => {
                self.options.create_efi = !self.options.create_efi;
            }
            Field::Filesystem => {
                self.options.filesystem = self.options.filesystem.next();
            }
            Field::SwapEnable => {
                self.options.swap_enabled = !self.options.swap_enabled;
            }
            Field::SwapSize => {
                if let Some(index) = SWAP_SIZES
                    .iter()
                    .position(|size| *size == self.options.swap_size_gb)
                {
                    let next = (index + 1) % SWAP_SIZES.len();
                    self.options.swap_size_gb = SWAP_SIZES[next];
                } else {
                    self.options.swap_size_gb = SWAP_SIZES[0];
                }
            }
            Field::Luks => {
                self.options.luks = !self.options.luks;
            }
            Field::ZfsSnapshots => {
                self.options.zfs_snapshots_enabled = !self.options.zfs_snapshots_enabled;
            }
            Field::ZfsCompression => {
                self.options.zfs_compression = !self.options.zfs_compression;
            }
            Field::Hostname => {
                if let Some(index) = HOSTNAME_SUGGESTIONS
                    .iter()
                    .position(|value| value == &self.options.hostname)
                {
                    let next = (index + 1) % HOSTNAME_SUGGESTIONS.len();
                    self.options.hostname = HOSTNAME_SUGGESTIONS[next].into();
                } else {
                    self.options.hostname = HOSTNAME_SUGGESTIONS[0].into();
                }
            }
            Field::Timezone => {
                if let Some(index) = TIMEZONES
                    .iter()
                    .position(|value| value == &self.options.timezone)
                {
                    let next = (index + 1) % TIMEZONES.len();
                    self.options.timezone = TIMEZONES[next].into();
                } else {
                    self.options.timezone = TIMEZONES[0].into();
                }
            }
            Field::Keymap => {
                if let Some(index) = KEYMAPS
                    .iter()
                    .position(|value| value == &self.options.keymap)
                {
                    let next = (index + 1) % KEYMAPS.len();
                    self.options.keymap = KEYMAPS[next].into();
                } else {
                    self.options.keymap = KEYMAPS[0].into();
                }
            }
            Field::DefaultLocale => {
                if let Some(index) = DEFAULT_LOCALES
                    .iter()
                    .position(|value| value == &self.options.default_locale)
                {
                    let next = (index + 1) % DEFAULT_LOCALES.len();
                    self.options.default_locale = DEFAULT_LOCALES[next].into();
                } else {
                    self.options.default_locale = DEFAULT_LOCALES[0].into();
                }
            }
            Field::NetworkMode => {
                self.options.network_mode = match self.options.network_mode {
                    NetworkMode::Dhcp => {
                        self.options.ip_address.clear();
                        self.options.gateway.clear();
                        self.options.nameserver.clear();
                        NetworkMode::Static
                    }
                    NetworkMode::Static => NetworkMode::Dhcp,
                };
            }
            Field::SshEnabled => {
                self.options.ssh_enabled = !self.options.ssh_enabled;
            }
            Field::PortageMethod => {
                self.options.portage_method = match self.options.portage_method {
                    PortageMethod::Rsync => PortageMethod::Git,
                    PortageMethod::Git => PortageMethod::Rsync,
                };
            }
            Field::PortageHistory => {
                self.options.portage_full_history = !self.options.portage_full_history;
            }
            Field::Mirror => {
                if let Some(index) = MIRRORS
                    .iter()
                    .position(|mirror| mirror == &self.options.mirror)
                {
                    let next = (index + 1) % MIRRORS.len();
                    self.options.mirror = MIRRORS[next].into();
                }
            }
            Field::Architecture => {
                if let Some(index) = ARCHITECTURE_OPTIONS
                    .iter()
                    .position(|arch| arch == &self.options.architecture)
                {
                    let next = (index + 1) % ARCHITECTURE_OPTIONS.len();
                    self.options.architecture = ARCHITECTURE_OPTIONS[next].into();
                }
            }
            Field::Unstable => {
                self.options.unstable = !self.options.unstable;
            }
            Field::Binpkg => {
                self.options.binpkg = !self.options.binpkg;
            }
            Field::Bootloader => {
                self.options.bootloader = self.options.bootloader.cycle();
            }
            Field::Package(idx) => {
                if let Some(choice) = self.package_choices.get_mut(*idx) {
                    choice.selected = !choice.selected;
                }
            }
            Field::InstallProfile(profile) => {
                self.apply_profile(*profile);
            }
            Field::Locale(idx) => {
                if let Some(choice) = self.locale_choices.get_mut(*idx) {
                    choice.selected = !choice.selected;
                }
            }
            Field::KernelChoice => {
                self.options.kernel_choice = match self.options.kernel_choice {
                    KernelChoice::Binary => KernelChoice::Source,
                    KernelChoice::Source => KernelChoice::Binary,
                };
            }
            _ => {}
        }
        self.saved = false;
    }

    fn apply_profile(&mut self, profile: InstallProfile) {
        self.selected_profile = profile;
        self.options.selected_profile = profile;
        self.options.use_flags = profile.use_flags().to_string();
        self.options.ssh_enabled = profile.enable_ssh();
        self.options.swap_enabled = profile.swap_enabled();
        self.options.kernel_choice = profile.kernel_choice();
        let profile_packages: Vec<String> =
            profile.packages().iter().map(|p| p.to_string()).collect();
        let profile_set: HashSet<_> = profile_packages.iter().cloned().collect();
        for choice in &mut self.package_choices {
            if profile_set.contains(&choice.label) {
                choice.selected = true;
            }
        }
        for pkg in profile_packages {
            if !self
                .package_choices
                .iter()
                .any(|choice| choice.label == pkg)
            {
                self.package_choices.push(SelectableOption {
                    label: pkg.clone(),
                    selected: true,
                });
            }
        }
        self.saved = false;
    }

    pub fn start_edit(&mut self, field: Field) {
        self.input_mode = InputMode::Editing(field.clone());
        self.input_buffer = self.field_value(&field);
    }

    pub fn commit_edit(&mut self, field: &Field) {
        let value = self.input_buffer.trim().to_string();
        match field {
            Field::NetworkInterface => self.options.network_interface = value,
            Field::IpAddress => self.options.ip_address = value,
            Field::Gateway => self.options.gateway = value,
            Field::Nameserver => self.options.nameserver = value,
            Field::SshKeys => self.options.ssh_keys = value,
            Field::RootPassword => self.options.root_password = value,
            Field::UserName => self.options.user_name = value,
            Field::UserPassword => self.options.user_password = value,
            Field::LuksPassword => self.options.luks_password = value,
            Field::ZfsPool => self.options.zfs_pool = value,
            Field::ZfsRootDataset => self.options.zfs_root_dataset = value,
            Field::ZfsHomeDataset => self.options.zfs_home_dataset = value,
            Field::AddPackage => {
                if !value.is_empty() {
                    self.package_choices.push(SelectableOption {
                        label: value.clone(),
                        selected: true,
                    });
                    self.log(format!("Added custom package: {}", value));
                }
            }
            _ => {}
        }
        self.input_buffer.clear();
        self.saved = false;
    }

    pub fn field_value(&self, field: &Field) -> String {
        match field {
            Field::Disk => self
                .disks
                .get(self.selected_disk)
                .map(|disk| {
                    if let Some(model) = &disk.model {
                        format!("{} ({}, {})", disk.path, disk.size, model)
                    } else {
                        format!("{} ({})", disk.path, disk.size)
                    }
                })
                .unwrap_or_else(|| "<no disk>".into()),
            Field::PartitionMode => match self.options.partition_mode {
                PartitionMode::FullDisk => "Full disk".into(),
                PartitionMode::Custom => "Keep existing partitions".into(),
            },
            Field::CreateEfi => format!("EFI: {}", self.options.create_efi),
            Field::Filesystem => self.options.filesystem.as_str().into(),
            Field::SwapEnable => format!("Swap: {}", self.options.swap_enabled),
            Field::SwapSize => format!("{} GB", self.options.swap_size_gb),
            Field::Luks => format!("LUKS: {}", self.options.luks),
            Field::LuksPassword => {
                if self.options.luks_password.is_empty() {
                    "<not set>".into()
                } else {
                    "********".into()
                }
            }
            Field::ZfsSnapshots => format!("Snapshots: {}", self.options.zfs_snapshots_enabled),
            Field::ZfsCompression => format!("Compression: {}", self.options.zfs_compression),
            Field::ZfsPool => self.options.zfs_pool.clone(),
            Field::ZfsRootDataset => self.options.zfs_root_dataset.clone(),
            Field::ZfsHomeDataset => self.options.zfs_home_dataset.clone(),
            Field::Hostname => self.options.hostname.clone(),
            Field::Timezone => self.options.timezone.clone(),
            Field::Keymap => self.options.keymap.clone(),
            Field::Locale(idx) => self
                .locale_choices
                .get(*idx)
                .map(|choice| choice.label.clone())
                .unwrap_or_default(),
            Field::DefaultLocale => self.options.default_locale.clone(),
            Field::NetworkMode => format!("{:?}", self.options.network_mode),
            Field::NetworkInterface => self.options.network_interface.clone(),
            Field::IpAddress => self.options.ip_address.clone(),
            Field::Gateway => self.options.gateway.clone(),
            Field::Nameserver => self.options.nameserver.clone(),
            Field::SshEnabled => format!("SSH: {}", self.options.ssh_enabled),
            Field::SshKeys => self.options.ssh_keys.clone(),
            Field::RootPassword => {
                if self.options.root_password.is_empty() {
                    "<not set>".into()
                } else {
                    "********".into()
                }
            }
            Field::UserName => self.options.user_name.clone(),
            Field::UserPassword => {
                if self.options.user_password.is_empty() {
                    "<not set>".into()
                } else {
                    "********".into()
                }
            }
            Field::PortageMethod => format!("{:?}", self.options.portage_method),
            Field::PortageHistory => format!("Full history: {}", self.options.portage_full_history),
            Field::Mirror => self.options.mirror.clone(),
            Field::Architecture => self.options.architecture.clone(),
            Field::Unstable => format!("Unstable: {}", self.options.unstable),
            Field::Binpkg => format!("Binary packages: {}", self.options.binpkg),
            Field::Package(idx) => self
                .package_choices
                .get(*idx)
                .map(|choice| choice.label.clone())
                .unwrap_or_default(),
            Field::Bootloader => self.options.bootloader.label().into(),
            Field::KernelChoice => format!("{:?}", self.options.kernel_choice),
            Field::InstallProfile(profile) => profile.label().to_string(),
            Field::AddPackage => "Press Enter to add custom package".into(),
        }
    }

    fn selected_locales(&self) -> Vec<String> {
        self.locale_choices
            .iter()
            .filter(|opt| opt.selected)
            .map(|opt| opt.label.clone())
            .collect()
    }

    fn selected_packages(&self) -> Vec<String> {
        self.package_choices
            .iter()
            .filter(|opt| opt.selected)
            .map(|opt| opt.label.clone())
            .collect()
    }

    // Command planner carrying over from main.rs lines ~775-1039.
    pub fn command_plan(&self) -> Vec<CommandPlanStep> {
        let disk = self
            .disks
            .get(self.selected_disk)
            .map(|d| d.path.clone())
            .unwrap_or_else(|| "/dev/sda".into());
        let mut steps = Vec::new();
        let mut part_index = 1;
        let efi_index = if self.options.create_efi {
            let idx = part_index;
            part_index += 1;
            Some(idx)
        } else {
            None
        };
        let root_index = part_index;
        part_index += 1;
        let swap_index = if self.options.swap_enabled {
            let idx = part_index;
            Some(idx)
        } else {
            None
        };
        let has_efi = self.options.create_efi && efi_index.is_some();
        if self.options.partition_mode == PartitionMode::FullDisk {
            steps.push(CommandPlanStep {
                description: "Erase disk metadata".into(),
                command: Some(format!("sgdisk --zap-all {}", disk)),
            });
        } else {
            steps.push(CommandPlanStep {
                description: "Custom partitioning mode (disk left intact)".into(),
                command: None,
            });
        }
        if let Some(idx) = efi_index {
            steps.push(CommandPlanStep {
                description: "Create EFI partition".into(),
                command: Some(format!("sgdisk -n{}:1M:+512M -t{}:ef00 {}", idx, idx, disk)),
            });
            steps.push(CommandPlanStep {
                description: "Format EFI".into(),
                command: Some(format!(
                    "mkfs.fat -F32 {}",
                    Self::partition_path(&disk, idx)
                )),
            });
        }
        steps.push(CommandPlanStep {
            description: "Create Linux root partition".into(),
            command: Some(format!(
                "sgdisk -n{}:0:0 -t{}:8300 {}",
                root_index, root_index, disk
            )),
        });
        if let Some(idx) = swap_index {
            steps.push(CommandPlanStep {
                description: "Create swap partition".into(),
                command: Some(format!(
                    "sgdisk -n{}:0:+{}G -t{}:8200 {}",
                    idx, self.options.swap_size_gb, idx, disk
                )),
            });
        }
        let root_device = if self.options.luks {
            let root_part = Self::partition_path(&disk, root_index);
            let luks_steps = if self.options.luks_password.is_empty() {
                plan_luks_root(&root_part, "gentoo_root")
            } else {
                let quoted = shell_single_quote(&self.options.luks_password);
                vec![
                    DiskPlanStep {
                        description: "LUKS format root".into(),
                        command: format!(
                            "printf '%s' {} | cryptsetup luksFormat {} --key-file=-",
                            quoted, root_part
                        ),
                    },
                    DiskPlanStep {
                        description: "Open LUKS mapping".into(),
                        command: format!(
                            "printf '%s' {} | cryptsetup open {} gentoo_root --key-file=-",
                            quoted, root_part
                        ),
                    },
                ]
            };
            self.append_disk_plan(&mut steps, luks_steps);
            "/dev/mapper/gentoo_root".into()
        } else {
            Self::partition_path(&disk, root_index)
        };
        let fs_context = FilesystemCommandContext {
            device: &root_device,
            root_mount: ROOT_MOUNT_POINT,
            home_mount: HOME_MOUNT_POINT,
            zfs_pool: &self.options.zfs_pool,
            zfs_root_dataset: &self.options.zfs_root_dataset,
            zfs_home_dataset: &self.options.zfs_home_dataset,
        };
        steps.extend(generate_fs_commands(
            self.options.filesystem,
            &fs_context,
            &self.options,
        ));
        if let Some(idx) = efi_index {
            let efi_path = Self::partition_path(&disk, idx);
            steps.push(CommandPlanStep {
                description: "Mount EFI".into(),
                command: Some(format!(
                    "mkdir -p /mnt/gentoo/boot && mount {} /mnt/gentoo/boot",
                    efi_path
                )),
            });
        }
        if let Some(idx) = swap_index {
            let swap_path = Self::partition_path(&disk, idx);
            steps.push(CommandPlanStep {
                description: "Format swap".into(),
                command: Some(format!("mkswap {}", swap_path)),
            });
            steps.push(CommandPlanStep {
                description: "Enable swap".into(),
                command: Some(format!("swapon {}", swap_path)),
            });
        }
        let stage3_variant = "openrc";
        let stage3_name = format!(
            "stage3-{}-{}-2026.0.tar.xz",
            self.options.architecture, stage3_variant
        );
        let stage3_url = format!(
            "{}/releases/{}/current-stage3-{}-{}/{}",
            self.options.mirror.trim_end_matches('/'),
            self.options.architecture,
            if self.options.unstable { "~" } else { "" },
            stage3_variant,
            stage3_name
        );
        steps.push(CommandPlanStep {
            description: "Download stage3".into(),
            command: Some(format!(
                "curl -L --retry 3 -o /tmp/{} {}",
                stage3_name, stage3_url
            )),
        });
        steps.push(CommandPlanStep {
            description: "Extract stage3".into(),
            command: Some(format!(
                "tar xpf /tmp/{} -C /mnt/gentoo --xattrs-include='*.*' --numeric-owner",
                stage3_name
            )),
        });
        steps.push(CommandPlanStep {
            description: "Generate fstab".into(),
            command: Some("genfstab -U /mnt/gentoo >> /mnt/gentoo/etc/fstab".into()),
        });
        if !self.options.root_password.is_empty() {
            let entry = format!("root:{}", self.options.root_password);
            steps.push(CommandPlanStep {
                description: "Set root password".into(),
                command: Some(chroot_cmd(&format!(
                    "echo {} | chpasswd",
                    shell_single_quote(&entry)
                ))),
            });
        }
        if let Some(sanitized_user) = sanitize_username(&self.options.user_name) {
            steps.push(CommandPlanStep {
                description: format!("Create user {}", sanitized_user),
                command: Some(chroot_cmd(&format!(
                    "useradd -m -G wheel -s /bin/bash {}",
                    shell_single_quote(&sanitized_user)
                ))),
            });
            if !self.options.user_password.is_empty() {
                let entry = format!("{}:{}", sanitized_user, self.options.user_password);
                steps.push(CommandPlanStep {
                    description: format!("Set password for {}", sanitized_user),
                    command: Some(chroot_cmd(&format!(
                        "echo {} | chpasswd",
                        shell_single_quote(&entry)
                    ))),
                });
            }
        }
        steps.push(CommandPlanStep {
            description: "Write hostname".into(),
            command: Some(format!(
                "echo '{}' > /mnt/gentoo/etc/hostname",
                self.options.hostname
            )),
        });
        steps.push(CommandPlanStep {
            description: "Set keymap".into(),
            command: Some(format!(
                "cat <<'EOF' > /mnt/gentoo/etc/conf.d/keymaps\nkeymap=\"{}\"\nconsolefont=\"\"\nEOF",
                self.options.keymap
            )),
        });
        steps.push(CommandPlanStep {
            description: "Configure timezone".into(),
            command: Some(format!(
                "ln -sf /usr/share/zoneinfo/{} /mnt/gentoo/etc/localtime",
                self.options.timezone
            )),
        });
        steps.push(CommandPlanStep {
            description: "Sync hardware clock".into(),
            command: Some("chroot /mnt/gentoo /bin/bash -c \"hwclock --systohc\"".into()),
        });
        let locales = self.selected_locales();
        if !locales.is_empty() {
            let locale_block = locales.join("\n");
            steps.push(CommandPlanStep {
                description: "Set locale.gen".into(),
                command: Some(format!(
                    "cat <<'EOF' > /mnt/gentoo/etc/locale.gen\n{}\nEOF",
                    locale_block
                )),
            });
            steps.push(CommandPlanStep {
                description: "Generate locales".into(),
                command: Some("chroot /mnt/gentoo /bin/bash -c \"locale-gen\"".into()),
            });
            steps.push(CommandPlanStep {
                description: "Set default locale".into(),
                command: Some(format!(
                    "echo 'LANG=\"{}\"' > /mnt/gentoo/etc/locale.conf",
                    self.options.default_locale
                )),
            });
        }
        let config_block = format!(
            r#"CFLAGS="-O2 -march=native -pipe"
CXXFLAGS="${{CFLAGS}}"
RUSTFLAGS="-C target-cpu=native"

MAKEOPTS="-j10"
EMERGE_DEFAULT_OPTS="--jobs=10 --load-average=8 --keep-going=y"

FEATURES="parallel-fetch ccache"
USE="X wayland elogind"
"#,
        );
        steps.push(CommandPlanStep {
            description: "Write make.conf".into(),
            command: Some(format!(
                "cat <<'EOF' > /mnt/gentoo/etc/portage/make.conf\n{}{}\nEOF",
                config_block,
                if self.options.binpkg {
                    r#"FEATURES="$FEATURES getbinpkg"
PORTAGE_BINHOST="https://distfiles.gentoo.org/releases/amd64/binpackages/23.0/x86-64/""#
                } else {
                    ""
                }
            )),
        });
        steps.push(CommandPlanStep {
            description: "Configure network".into(),
            command: Some(self.network_config_block()),
        });
        steps.extend(self.network_service_steps());
        if self.options.ssh_enabled {
            steps.extend(self.ssh_service_steps());
        }
        if self.options.ssh_enabled {
            if !self.options.ssh_keys.is_empty() {
                steps.push(CommandPlanStep {
                    description: "Write SSH keys".into(),
                    command: Some(format!(
                        "mkdir -p /mnt/gentoo/root/.ssh && cat <<'EOF' > /mnt/gentoo/root/.ssh/authorized_keys\n{}\nEOF",
                        self.options.ssh_keys
                    )),
                });
            }
        }
        steps.extend(self.bootloader_steps(&disk, has_efi));
        let portage_cmd = match self.options.portage_method {
            PortageMethod::Git => "emerge --sync --repo=gentoo",
            PortageMethod::Rsync => "emerge --sync",
        };
        let mut sync_cmd = portage_cmd.to_string();
        if self.options.portage_full_history {
            sync_cmd = format!("env PORTAGE_GIT_SYNC_FULL_HISTORY=1 {}", sync_cmd);
        }
        steps.push(CommandPlanStep {
            description: "Sync Portage tree".into(),
            command: Some(sync_cmd),
        });
        let package_list = self.selected_packages();
        if !package_list.is_empty() {
            steps.push(CommandPlanStep {
                description: "Install extra packages".into(),
                command: Some(format!(
                    "chroot /mnt/gentoo /bin/bash -c \"emerge {}\"",
                    package_list.join(" ")
                )),
            });
        }
        let kernel_cmd = match self.options.kernel_choice {
            KernelChoice::Binary => "chroot /mnt/gentoo /bin/bash -c \"emerge gentoo-sources\"",
            KernelChoice::Source => {
                "chroot /mnt/gentoo /bin/bash -c \"emerge sys-kernel/gentoo-sources\""
            }
        };
        steps.push(CommandPlanStep {
            description: "Install kernel".into(),
            command: Some(kernel_cmd.into()),
        });
        steps
    }

    fn partition_path(disk: &str, index: usize) -> String {
        if disk.ends_with(|c: char| c.is_ascii_digit()) {
            format!("{}p{}", disk, index)
        } else {
            format!("{}{}", disk, index)
        }
    }

    fn network_config_block(&self) -> String {
        let mut lines = vec![format!("modules=\"loop\"")];
        lines.push(format!("keymap=\"{}\"", self.options.keymap));
        match self.options.network_mode {
            NetworkMode::Dhcp => {
                lines.push(format!("iface_{}=\"dhcp\"", self.options.network_interface));
            }
            NetworkMode::Static => {
                lines.push(format!(
                    "iface_{}=\"static\"",
                    self.options.network_interface
                ));
                if !self.options.ip_address.is_empty() {
                    lines.push(format!(
                        "address_{}=\"{}\"",
                        self.options.network_interface, self.options.ip_address
                    ));
                }
                if !self.options.gateway.is_empty() {
                    lines.push(format!(
                        "gateway_{}=\"{}\"",
                        self.options.network_interface, self.options.gateway
                    ));
                }
                if !self.options.nameserver.is_empty() {
                    lines.push(format!("dns_servers=\"{}\"", self.options.nameserver));
                }
            }
        }
        format!(
            "cat <<'EOF' > /mnt/gentoo/etc/conf.d/net\n{}\nEOF",
            lines.join("\n")
        )
    }

    fn network_service_steps(&self) -> Vec<CommandPlanStep> {
        let iface = sanitize_interface_name(&self.options.network_interface);
        vec![
            CommandPlanStep {
                description: format!("Enable OpenRC network ({iface})"),
                command: Some(chroot_cmd(&format!("rc-update add net.{} default", iface))),
            },
            CommandPlanStep {
                description: "Enable loopback network".into(),
                command: Some(chroot_cmd("rc-update add net.lo default")),
            },
        ]
    }

    fn ssh_service_steps(&self) -> Vec<CommandPlanStep> {
        vec![CommandPlanStep {
            description: "Enable SSH service".into(),
            command: Some(chroot_cmd("rc-update add sshd default")),
        }]
    }

    fn bootloader_steps(&self, disk: &str, has_efi: bool) -> Vec<CommandPlanStep> {
        let mut steps = Vec::new();
        match self.options.bootloader {
            BootloaderChoice::Grub => {
                let target = if has_efi { "x86_64-efi" } else { "i386-pc" };
                let install_cmd = if has_efi {
                    format!(
                        "grub-install --target={} --efi-directory=/boot --bootloader-id=Gentoo --recheck",
                        target
                    )
                } else {
                    format!("grub-install --target={} {}", target, disk)
                };
                steps.push(CommandPlanStep {
                    description: "Install GRUB bootloader".into(),
                    command: Some(chroot_cmd(&install_cmd)),
                });
                steps.push(CommandPlanStep {
                    description: "Generate GRUB config".into(),
                    command: Some(chroot_cmd("grub-mkconfig -o /boot/grub/grub.cfg")),
                });
            }
            BootloaderChoice::Limine => {
                let install_cmd = if has_efi {
                    format!("limine-install --efi --path=/mnt/gentoo/boot {}", disk)
                } else {
                    format!("limine-install --path=/mnt/gentoo/boot {}", disk)
                };
                steps.push(CommandPlanStep {
                    description: "Install Limine bootloader".into(),
                    command: Some(install_cmd),
                });
                steps.push(CommandPlanStep {
                    description: "Verify Limine descriptors".into(),
                    command: Some("ls /mnt/gentoo/boot/limine.cfg".into()),
                });
                steps.push(CommandPlanStep {
                    description: "Show Limine install info".into(),
                    command: Some("limine-install --info /mnt/gentoo/boot/limine.cfg".into()),
                });
            }
        }
        steps
    }

    fn append_disk_plan(&self, steps: &mut Vec<CommandPlanStep>, disk_plan: Vec<DiskPlanStep>) {
        steps.extend(disk_plan.into_iter().map(|step| CommandPlanStep {
            description: step.description,
            command: Some(step.command),
        }));
    }

    // gentoo.conf writer originally near lines 1085-1102 in main.rs.
    pub fn save_config(&mut self) -> io::Result<()> {
        let config = GentooConfig {
            options: self.options.clone(),
            locales: self.selected_locales(),
            packages: self.selected_packages(),
            commands: self
                .command_plan()
                .into_iter()
                .filter_map(|step| step.command)
                .collect(),
        };
        let toml = toml::to_string_pretty(&config)
            .map_err(|err| io::Error::new(io::ErrorKind::Other, err))?;
        fs::write("gentoo.conf", toml)?;
        self.saved = true;
        self.log("gentoo.conf written");
        Ok(())
    }

    pub fn commit_install(&mut self) {
        if self.options.dry_run {
            self.log("Dry run mode; commands are available in the review screen.");
            return;
        }
        let needs_confirmation = self.target_disk_has_existing_data();
        if !self.confirm_wipe {
            self.confirm_wipe = true;
            if needs_confirmation {
                let disk_name = self
                    .selected_disk_info()
                    .map(|disk| disk.path.clone())
                    .unwrap_or_else(|| "<disk>".into());
                self.log(format!(
                    "{} has existing partitions or mounts; press C again to wipe.",
                    disk_name
                ));
            } else {
                self.log("Press C again to confirm disk wipe and begin real install.");
            }
            return;
        }
        self.confirm_wipe = false;
        self.log("Starting installer commands...");
        for step in self.command_plan() {
            if let Some(cmd) = step.command {
                self.log(format!("Running: {}", cmd));
                let status = Command::new("sh").arg("-c").arg(&cmd).status();
                match status {
                    Ok(status) if status.success() => {
                        self.log(format!("Success: {}", step.description));
                    }
                    Ok(status) => {
                        self.log(format!(
                            "Command failed ({:?}): {}",
                            status.code(),
                            step.description
                        ));
                        break;
                    }
                    Err(err) => {
                        self.log(format!("Failed to spawn command: {}", err));
                        break;
                    }
                }
            }
        }
        self.log("Installer run complete. Exiting...");
        self.should_quit = true;
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        if self.status.len() == 4 {
            self.status.pop_front();
        }
        self.status.push_back(msg.into());
    }
}

const ROOT_MOUNT_POINT: &str = "/mnt/gentoo";
const HOME_MOUNT_POINT: &str = "/mnt/gentoo/home";

// Filesystem-specific actions moved directly from main.rs early sections (lines ~1163-1258).
struct FilesystemCommandContext<'a> {
    device: &'a str,
    root_mount: &'a str,
    home_mount: &'a str,
    zfs_pool: &'a str,
    zfs_root_dataset: &'a str,
    zfs_home_dataset: &'a str,
}

fn generate_fs_commands(
    fs: Filesystem,
    context: &FilesystemCommandContext,
    options: &InstallerOptions,
) -> Vec<CommandPlanStep> {
    // Derived from the filesystem handling block that was inside main.rs before the refactor (around lines 1168-1259).
    let mut commands = vec![CommandPlanStep {
        description: "Ensure Gentoo mountpoint exists".into(),
        command: Some(format!("mkdir -p {}", context.root_mount)),
    }];
    match fs {
        Filesystem::Btrfs => {
            commands.push(CommandPlanStep {
                description: "Format root filesystem (BTRFS)".into(),
                command: Some(format!("mkfs.btrfs -f {}", context.device)),
            });
            commands.push(CommandPlanStep {
                description: "Mount raw BTRFS device".into(),
                command: Some(format!("mount {} {}", context.device, context.root_mount)),
            });
            commands.push(CommandPlanStep {
                description: "Create @ subvolume".into(),
                command: Some(format!("btrfs subvolume create {}/@", context.root_mount)),
            });
            commands.push(CommandPlanStep {
                description: "Create @home subvolume".into(),
                command: Some(format!(
                    "btrfs subvolume create {}/@home",
                    context.root_mount
                )),
            });
            commands.push(CommandPlanStep {
                description: "Unmount temporary BTRFS mount".into(),
                command: Some(format!("umount {}", context.root_mount)),
            });
            commands.push(CommandPlanStep {
                description: "Mount @ subvolume".into(),
                command: Some(format!(
                    "mount -o compress=zstd,noatime,subvol=@ {} {}",
                    context.device, context.root_mount
                )),
            });
            // Snapshot addition keeping parity with the original main.rs snapshot intent (~1180-1195).
            commands.push(CommandPlanStep {
                description: "Snapshot @ for rollback".into(),
                command: Some(format!(
                    "btrfs subvolume snapshot {}/@ {}/@installer",
                    context.root_mount, context.root_mount
                )),
            });
            commands.push(CommandPlanStep {
                description: "Prepare home mountpoint".into(),
                command: Some(format!("mkdir -p {}", context.home_mount)),
            });
            commands.push(CommandPlanStep {
                description: "Mount @home subvolume".into(),
                command: Some(format!(
                    "mount -o compress=zstd,noatime,subvol=@home {} {}",
                    context.device, context.home_mount
                )),
            });
        }
        Filesystem::Zfs => {
            // Extended ZFS sequencing derived from main.rs lines ~1163-1210.
            let params = ZfsPlanParams {
                pool_device: context.device,
                pool: context.zfs_pool,
                root_dataset: context.zfs_root_dataset,
                home_dataset: context.zfs_home_dataset,
                root_mount: context.root_mount,
                home_mount: context.home_mount,
                snapshots_enabled: options.zfs_snapshots_enabled,
                compression_enabled: options.zfs_compression,
            };
            commands.extend(
                plan_zfs_root(&params)
                    .into_iter()
                    .map(|step| CommandPlanStep {
                        description: step.description,
                        command: Some(step.command),
                    }),
            );
        }
        Filesystem::Ext4 => {
            commands.push(CommandPlanStep {
                description: "Format root filesystem (EXT4)".into(),
                command: Some(format!("mkfs.ext4 -F {}", context.device)),
            });
            commands.push(CommandPlanStep {
                description: "Mount root filesystem".into(),
                command: Some(format!("mount {} {}", context.device, context.root_mount)),
            });
        }
        Filesystem::Xfs => {
            commands.push(CommandPlanStep {
                description: "Format root filesystem (XFS)".into(),
                command: Some(format!("mkfs.xfs -f {}", context.device)),
            });
            commands.push(CommandPlanStep {
                description: "Mount root filesystem".into(),
                command: Some(format!("mount {} {}", context.device, context.root_mount)),
            });
        }
    }
    commands
}

fn chroot_cmd(inner: &str) -> String {
    let escaped = inner.replace('\\', "\\\\").replace('"', "\\\"");
    format!("chroot /mnt/gentoo /bin/bash -c \"{}\"", escaped)
}

fn shell_single_quote(value: &str) -> String {
    let mut escaped = String::from("'");
    for ch in value.chars() {
        if ch == '\'' {
            escaped.push_str("'\"'\"'");
        } else {
            escaped.push(ch);
        }
    }
    escaped.push('\'');
    escaped
}

fn sanitize_interface_name(value: &str) -> String {
    let filtered: String = value
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == '.')
        .collect();
    if filtered.is_empty() {
        "eth0".into()
    } else {
        filtered
    }
}

fn sanitize_username(value: &str) -> Option<String> {
    let filtered: String = value
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if filtered.is_empty() {
        None
    } else {
        Some(filtered)
    }
}
