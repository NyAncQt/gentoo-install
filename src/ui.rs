use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};

// UI rendering helpers moved from the pre-refactor main.rs (approx. lines 1347-1823).
use crate::disk::Disk;
use crate::installer::{
    ARCHITECTURE_OPTIONS, App, Field, Filesystem, InputMode, InstallProfile, MIRRORS, Screen,
};

pub fn ui(f: &mut ratatui::Frame, app: &App) {
    let size = f.size();
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(4),
        ])
        .split(size);
    let header_line = app.status_line();
    let header = Paragraph::new(Text::from(Line::from(vec![
        Span::styled(
            "Oddlama-style Gentoo Installer",
            Style::default()
                .fg(Color::LightGreen)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(&header_line, Style::default().fg(Color::White)),
    ])))
    .block(Block::default().borders(Borders::ALL).title("Header"));
    f.render_widget(header, layout[0]);
    match app.screen {
        Screen::Review => render_review(f, layout[1], app),
        Screen::Help => render_help(f, layout[1]),
        Screen::Disk => render_disk_screen(f, layout[1], app),
        Screen::System => render_system_screen(f, layout[1], app),
        Screen::Gentoo => render_gentoo_screen(f, layout[1], app),
        Screen::Packages => render_packages_screen(f, layout[1], app),
    }
    let mut spans = vec![
        Span::styled("[S] Save", Style::default().fg(Color::Yellow)),
        Span::raw("  "),
        Span::styled("[C] Commit", Style::default().fg(Color::LightCyan)),
        Span::raw("  "),
        Span::styled("[H] Help", Style::default().fg(Color::LightMagenta)),
        Span::raw("  "),
        Span::styled("[Q] Quit", Style::default().fg(Color::Red)),
        Span::raw("  "),
        Span::styled(
            match app.input_mode {
                InputMode::Normal => "Input: Normal",
                InputMode::Editing(_) => "Input: Editing",
            },
            Style::default().add_modifier(Modifier::BOLD),
        ),
    ];
    if let InputMode::Editing(_) = app.input_mode {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!("Buffer: {}", app.input_buffer),
            Style::default().fg(Color::LightGreen),
        ));
    }
    for line in app.status.iter() {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(line.clone(), Style::default().fg(Color::Gray)));
    }
    let footer = Paragraph::new(Text::from(Line::from(spans)))
        .block(Block::default().borders(Borders::ALL).title("Actions"));
    f.render_widget(footer, layout[2]);
}

fn is_active_field(app: &App, expected: &Field) -> bool {
    matches!(app.current_field(), Some(active) if active == *expected)
}

fn render_disk_screen(f: &mut ratatui::Frame, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(area);
    let mut disk_state = ListState::default();
    disk_state.select(Some(app.selected_disk));
    let disk_items: Vec<ListItem> = app
        .disks
        .iter()
        .enumerate()
        .map(|(idx, disk)| {
            let mut spans = vec![Span::raw(format!("{} ", disk.path))];
            spans.push(Span::styled(
                disk.size.as_str(),
                if app.selected_disk == idx {
                    Style::default().fg(Color::LightYellow)
                } else {
                    Style::default()
                },
            ));
            let model_label = disk.model.as_deref().unwrap_or("unknown model");
            spans.push(Span::styled(
                format!(" ({model_label})"),
                Style::default().fg(Color::Gray),
            ));
            let status = if disk.is_used() {
                Span::styled(
                    " [in use]",
                    Style::default()
                        .fg(Color::LightRed)
                        .add_modifier(Modifier::BOLD),
                )
            } else {
                Span::styled(" [clean]", Style::default().fg(Color::LightGreen))
            };
            spans.push(status);
            let item = ListItem::new(Line::from(spans));
            if app.selected_disk == idx { item } else { item }
        })
        .collect();
    let disk_block = Block::default()
        .borders(Borders::ALL)
        .title("Disks (Space/Enter to rotate)")
        .border_style(if is_active_field(app, &Field::Disk) {
            Style::default().fg(Color::LightYellow)
        } else {
            Style::default()
        });
    let disk_list = List::new(disk_items).block(disk_block);
    f.render_stateful_widget(disk_list, chunks[0], &mut disk_state);

    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(3)])
        .split(chunks[1]);

    let mut disk_options = vec![
        (Field::PartitionMode, "Partitioning"),
        (Field::CreateEfi, "EFI slot"),
        (Field::Filesystem, "Root filesystem"),
        (Field::SwapEnable, "Swap"),
        (Field::SwapSize, "Swap size (GB)"),
        (Field::Luks, "LUKS"),
        (Field::LuksPassword, "LUKS passphrase"),
    ];
    if app.options.filesystem == Filesystem::Zfs {
        disk_options.extend([
            (Field::ZfsSnapshots, "ZFS snapshots"),
            (Field::ZfsCompression, "ZFS compression"),
            (Field::ZfsPool, "ZFS pool"),
            (Field::ZfsRootDataset, "ZFS root dataset"),
            (Field::ZfsHomeDataset, "ZFS home dataset"),
        ]);
    }
    let picker_items: Vec<ListItem> = disk_options
        .iter()
        .map(|(field, label)| {
            let is_active = is_active_field(app, field);
            let value = app.field_value(field);
            let prefix = if is_active { "▸ " } else { "  " };
            let style = if is_active {
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let content = Line::from(vec![
                Span::styled(
                    format!("{prefix}{label}: "),
                    Style::default().fg(Color::Gray),
                ),
                Span::styled(value, style),
            ]);
            ListItem::new(content)
        })
        .collect();
    let options_block = Block::default()
        .borders(Borders::ALL)
        .title("Disk & Partitioning Options");
    let options_list = List::new(picker_items).block(options_block);
    f.render_widget(options_list, right_chunks[0]);

    let warning_text = if let Some(disk) = app.selected_disk_info() {
        if let Some(mounts) = disk.mount_summary() {
            format!("Mounted partitions detected: {}", mounts)
        } else if disk.has_partitions {
            "Disk has existing partitions.".into()
        } else {
            "Disk appears clean.".into()
        }
    } else {
        "No disk selected.".into()
    };
    let warning_style = if app
        .selected_disk_info()
        .map(|disk: &Disk| disk.is_used())
        .unwrap_or(false)
    {
        Style::default().fg(Color::LightRed)
    } else {
        Style::default().fg(Color::LightGreen)
    };
    let warning = Paragraph::new(Text::from(Line::from(Span::styled(
        warning_text,
        warning_style,
    ))))
    .block(Block::default().borders(Borders::ALL).title("Disk Health"));
    f.render_widget(warning, right_chunks[1]);
}

fn render_system_screen(f: &mut ratatui::Frame, area: Rect, app: &App) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Min(4),
        ])
        .split(area);
    let general_fields = vec![
        Field::Hostname,
        Field::Timezone,
        Field::Keymap,
        Field::DefaultLocale,
        Field::RootPassword,
        Field::UserName,
        Field::UserPassword,
    ];
    let general_items: Vec<ListItem> = general_fields
        .iter()
        .map(|field| {
            let is_active = is_active_field(app, field);
            let value = app.field_value(field);
            let label = match field {
                Field::Hostname => "Hostname",
                Field::Timezone => "Timezone",
                Field::Keymap => "Keymap",
                Field::DefaultLocale => "Default locale",
                Field::RootPassword => "Root password",
                Field::UserName => "User",
                Field::UserPassword => "User password",
                _ => "",
            };
            let style = if is_active {
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let content = Line::from(vec![
                Span::styled(format!("{}: ", label), Style::default().fg(Color::Gray)),
                Span::styled(value, style),
            ]);
            ListItem::new(content)
        })
        .collect();
    f.render_widget(
        List::new(general_items).block(Block::default().borders(Borders::ALL).title("General")),
        rows[0],
    );

    let network_fields = vec![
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
    let network_items: Vec<ListItem> = network_fields
        .iter()
        .map(|field| {
            let is_active = is_active_field(app, field);
            let value = app.field_value(field);
            let label = match field {
                Field::NetworkMode => "Network mode",
                Field::NetworkInterface => "Interface",
                Field::IpAddress => "Static IP",
                Field::Gateway => "Gateway",
                Field::Nameserver => "Nameserver",
                Field::SshEnabled => "SSH",
                Field::SshKeys => "SSH keys",
                _ => "",
            };
            let style = if is_active {
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let content = Line::from(vec![
                Span::styled(format!("{}: ", label), Style::default().fg(Color::Gray)),
                Span::styled(value, style),
            ]);
            ListItem::new(content)
        })
        .collect();
    f.render_widget(
        List::new(network_items).block(Block::default().borders(Borders::ALL).title("Network")),
        rows[1],
    );

    let locale_items: Vec<ListItem> = app
        .locale_choices
        .iter()
        .enumerate()
        .map(|(idx, choice)| {
            let is_active = is_active_field(app, &Field::Locale(idx));
            let checkbox = if choice.selected { "[x]" } else { "[ ]" };
            let style = if is_active {
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let content = Line::from(vec![
                Span::styled(checkbox, Style::default().fg(Color::Gray)),
                Span::raw(" "),
                Span::styled(&choice.label, style),
            ]);
            ListItem::new(content)
        })
        .collect();
    f.render_widget(
        List::new(locale_items).block(Block::default().borders(Borders::ALL).title("Locales")),
        rows[2],
    );
}

fn render_gentoo_screen(f: &mut ratatui::Frame, area: Rect, app: &App) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(area);
    let left_fields = vec![
        Field::PortageMethod,
        Field::PortageHistory,
        Field::Mirror,
        Field::Architecture,
        Field::Unstable,
        Field::Binpkg,
        Field::Bootloader,
        Field::KernelChoice,
    ];
    let left_items: Vec<ListItem> = left_fields
        .iter()
        .map(|field| {
            let is_active = is_active_field(app, field);
            let label = match field {
                Field::PortageMethod => "Portage sync",
                Field::PortageHistory => "Git history",
                Field::Mirror => "Mirror",
                Field::Architecture => "Architecture",
                Field::Unstable => "Unstable",
                Field::Binpkg => "Binary host",
                Field::Bootloader => "Bootloader",
                Field::KernelChoice => "Kernel",
                _ => "",
            };
            let value = app.field_value(field);
            let style = if is_active {
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let content = Line::from(vec![
                Span::styled(format!("{}: ", label), Style::default().fg(Color::Gray)),
                Span::styled(value, style),
            ]);
            ListItem::new(content)
        })
        .collect();
    f.render_widget(
        List::new(left_items).block(Block::default().borders(Borders::ALL).title("Portage")),
        cols[0],
    );

    let mut mirror_state = ListState::default();
    if let Some(idx) = MIRRORS.iter().position(|m| m == &app.options.mirror) {
        mirror_state.select(Some(idx));
    }
    let mirror_style = if is_active_field(app, &Field::Mirror) {
        Style::default().fg(Color::LightYellow)
    } else {
        Style::default()
    };
    let mirror_items: Vec<ListItem> = MIRRORS
        .iter()
        .map(|mirror| {
            let style = if mirror == &app.options.mirror {
                mirror_style.add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(Line::from(Span::styled(*mirror, style)))
        })
        .collect();
    f.render_stateful_widget(
        List::new(mirror_items).block(Block::default().borders(Borders::ALL).title("Mirrors")),
        cols[1],
        &mut mirror_state,
    );

    let arch_items: Vec<ListItem> = ARCHITECTURE_OPTIONS
        .iter()
        .map(|arch| {
            let style = if arch == &app.options.architecture {
                if is_active_field(app, &Field::Architecture) {
                    Style::default()
                        .fg(Color::LightYellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().add_modifier(Modifier::BOLD)
                }
            } else {
                Style::default()
            };
            ListItem::new(Line::from(Span::styled(*arch, style)))
        })
        .collect();
    f.render_widget(
        List::new(arch_items).block(Block::default().borders(Borders::ALL).title("Architecture")),
        cols[1],
    );
}

fn render_packages_screen(f: &mut ratatui::Frame, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7),
            Constraint::Min(6),
            Constraint::Length(3),
        ])
        .split(area);
    let profile_items: Vec<ListItem> = InstallProfile::all()
        .iter()
        .map(|profile| {
            let is_selected = *profile == app.selected_profile;
            let is_active = is_active_field(app, &Field::InstallProfile(*profile));
            let profile_style = if is_active {
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let label_style = if is_selected {
                profile_style
                    .fg(Color::LightGreen)
                    .add_modifier(Modifier::BOLD)
            } else {
                profile_style
            };
            let mut spans = vec![Span::styled(
                if is_selected { "[*]" } else { "[ ]" },
                Style::default().fg(Color::Gray),
            )];
            spans.push(Span::raw(" "));
            spans.push(Span::styled(profile.label(), label_style));
            spans.push(Span::raw(" - "));
            spans.push(Span::styled(profile.description(), profile_style));
            ListItem::new(Line::from(spans))
        })
        .collect();
    f.render_widget(
        List::new(profile_items).block(
            Block::default()
                .borders(Borders::ALL)
                .title("Install profiles"),
        ),
        chunks[0],
    );
    let mut state = ListState::default();
    if let Some(field) = app.current_field() {
        if let Field::Package(idx) = field {
            state.select(Some(idx));
        }
    }
    let package_items: Vec<ListItem> = app
        .package_choices
        .iter()
        .enumerate()
        .map(|(idx, choice)| {
            let is_active = is_active_field(app, &Field::Package(idx));
            let checkbox = if choice.selected { "[x]" } else { "[ ]" };
            let style = if is_active {
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let mut spans = vec![Span::styled(checkbox, Style::default().fg(Color::Gray))];
            spans.push(Span::raw(" "));
            spans.push(Span::styled(&choice.label, style));
            ListItem::new(Line::from(spans))
        })
        .collect();
    f.render_stateful_widget(
        List::new(package_items).block(
            Block::default()
                .borders(Borders::ALL)
                .title("Extra packages"),
        ),
        chunks[1],
        &mut state,
    );
    let add_block = Block::default()
        .borders(Borders::ALL)
        .title("Add custom package (Enter)")
        .border_style(if is_active_field(app, &Field::AddPackage) {
            Style::default().fg(Color::LightYellow)
        } else {
            Style::default()
        });
    let add_view = Paragraph::new(Text::from(Line::from(Span::raw(
        "Press Enter to type a package name and add it to the list.",
    ))))
    .block(add_block);
    f.render_widget(add_view, chunks[2]);
}

fn render_review(f: &mut ratatui::Frame, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);
    let summary_lines = vec![
        format!(
            "Disk: {}",
            app.disks
                .get(app.selected_disk)
                .map(|d| d.path.clone())
                .unwrap_or_else(|| "<no disk>".into())
        ),
        format!("Filesystem: {}", app.options.filesystem.as_str()),
        format!("Bootloader: {}", app.options.bootloader.label()),
        format!("ZFS pool: {}", app.options.zfs_pool),
        format!("ZFS root dataset: {}", app.options.zfs_root_dataset),
        format!("ZFS home dataset: {}", app.options.zfs_home_dataset),
        format!("ZFS snapshots: {}", app.options.zfs_snapshots_enabled),
        format!("ZFS compression: {}", app.options.zfs_compression),
        format!("Hostname: {}", app.options.hostname),
        format!("Timezone: {}", app.options.timezone),
        format!("Keymap: {}", app.options.keymap),
        format!("Locale: {}", app.options.default_locale),
        format!("Network: {:?}", app.options.network_mode),
        format!("Init: OpenRC"),
        format!("Portage sync: {:?}", app.options.portage_method),
        format!("Mirror: {}", app.options.mirror),
        format!("Architecture: {}", app.options.architecture),
        format!("Kernel: {:?}", app.options.kernel_choice),
        if app.options.dry_run {
            "Dry run: yes".into()
        } else {
            "Dry run: no".into()
        },
    ];
    let summary = summary_lines
        .into_iter()
        .map(|line| ListItem::new(Line::from(Span::raw(line))))
        .collect::<Vec<_>>();
    let summary_list =
        List::new(summary).block(Block::default().borders(Borders::ALL).title("Review"));
    f.render_widget(summary_list, chunks[0]);
    let plan_steps = app.command_plan();
    let plan_items = plan_steps
        .iter()
        .map(|step| {
            let command = step
                .command
                .as_ref()
                .map(|c: &String| c.as_str())
                .unwrap_or("<skipped>");
            ListItem::new(Line::from(vec![
                Span::styled(&step.description, Style::default().fg(Color::LightCyan)),
                Span::raw(": "),
                Span::raw(command),
            ]))
        })
        .collect::<Vec<_>>();
    let plan =
        List::new(plan_items).block(Block::default().borders(Borders::ALL).title("Command plan"));
    f.render_widget(plan, chunks[1]);
}

fn render_help(f: &mut ratatui::Frame, area: Rect) {
    let help_lines = vec![
        Line::from(Span::raw(
            "Use the disk menu to pick the target and partition setup.",
        )),
        Line::from(Span::raw(
            "System menu covers hostname, locale, and networking.",
        )),
        Line::from(Span::raw(
            "Gentoo options let you pick mirrors, architecture, and kernel.",
        )),
        Line::from(Span::raw(
            "Package screen is a multi-select with custom entries on demand.",
        )),
        Line::from(Span::raw(
            "Save writes gentoo.conf; commit runs commands (dry-run controlled by flag).",
        )),
        Line::from(Span::raw(
            "Tab/Right steps forward, Left wraps backwards, Q quits.",
        )),
    ];
    let help = Paragraph::new(Text::from(help_lines))
        .block(Block::default().borders(Borders::ALL).title("Help"));
    f.render_widget(help, area);
}
