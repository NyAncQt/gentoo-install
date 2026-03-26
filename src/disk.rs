use std::{collections::HashMap, process::Command};

#[derive(Clone)]
pub struct Disk {
    pub path: String,
    pub size: String,
    pub model: Option<String>,
    pub has_partitions: bool,
    pub mountpoints: Vec<String>,
}

impl Disk {
    pub fn is_used(&self) -> bool {
        self.has_partitions || !self.mountpoints.is_empty()
    }

    pub fn mount_summary(&self) -> Option<String> {
        if self.mountpoints.is_empty() {
            None
        } else {
            Some(self.mountpoints.join(", "))
        }
    }
}

/// This disk detection logic was previously embedded in main.rs around lines 286-360.
pub fn detect_disks() -> Vec<Disk> {
    if let Ok(output) = Command::new("lsblk")
        .args(["-P", "-o", "NAME,TYPE,SIZE,MODEL,MOUNTPOINT,PKNAME"])
        .output()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        let mut disk_order = Vec::new();
        let mut disk_map = HashMap::new();
        for line in text.lines() {
            let fields = parse_lsblk_fields(line);
            let name = match fields.get("NAME") {
                Some(name) => name.clone(),
                None => continue,
            };
            match fields.get("TYPE").map(|v| v.as_str()) {
                Some("disk") => {
                    let size = fields
                        .get("SIZE")
                        .cloned()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "unknown".into());
                    let model = fields
                        .get("MODEL")
                        .and_then(|m| if m.is_empty() { None } else { Some(m.clone()) });
                    let mut mountpoints = Vec::new();
                    if let Some(mount) = fields.get("MOUNTPOINT") {
                        if !mount.is_empty() {
                            mountpoints.push(mount.clone());
                        }
                    }
                    disk_order.push(name.clone());
                    disk_map.insert(
                        name.clone(),
                        Disk {
                            path: format!("/dev/{}", name),
                            size,
                            model,
                            has_partitions: false,
                            mountpoints,
                        },
                    );
                }
                Some("part") => {
                    if let Some(parent) = fields.get("PKNAME") {
                        if let Some(disk) = disk_map.get_mut(parent) {
                            disk.has_partitions = true;
                            if let Some(mount) = fields.get("MOUNTPOINT") {
                                if !mount.is_empty() {
                                    disk.mountpoints.push(mount.clone());
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if !disk_order.is_empty() {
            return disk_order
                .into_iter()
                .filter_map(|name| disk_map.remove(&name))
                .collect();
        }
    }
    Vec::new()
}

fn parse_lsblk_fields(line: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut chars = line.chars().peekable();
    while let Some(_) = chars.peek() {
        while let Some(&ch) = chars.peek() {
            if ch.is_whitespace() {
                chars.next();
            } else {
                break;
            }
        }
        let mut key = String::new();
        while let Some(&ch) = chars.peek() {
            if ch == '=' {
                chars.next();
                break;
            }
            key.push(ch);
            chars.next();
        }
        if key.is_empty() {
            break;
        }
        let value = if matches!(chars.peek(), Some('"')) {
            chars.next();
            let mut buf = String::new();
            while let Some(ch) = chars.next() {
                if ch == '"' {
                    break;
                }
                buf.push(ch);
            }
            buf
        } else {
            let mut buf = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() {
                    break;
                }
                buf.push(ch);
                chars.next();
            }
            buf
        };
        map.insert(key, value);
    }
    map
}

#[derive(Clone)]
pub struct DiskPlanStep {
    pub description: String,
    pub command: String,
}

/// Generate the two-step LUKS workflow that previously lived inside main.rs around lines 762-780.
pub fn plan_luks_root(root_partition: &str, mapping: &str) -> Vec<DiskPlanStep> {
    vec![
        DiskPlanStep {
            description: "LUKS format root partition".into(),
            command: format!("cryptsetup luksFormat {}", root_partition),
        },
        DiskPlanStep {
            description: "Open LUKS mapping".into(),
            command: format!("cryptsetup open {} {}", root_partition, mapping),
        },
    ]
}

/// Parameters for orchestrating a ZFS root + home layout, based on the original main.rs ZFS branch (~1163-1210).
pub struct ZfsPlanParams<'a> {
    pub pool_device: &'a str,
    pub pool: &'a str,
    pub root_dataset: &'a str,
    pub home_dataset: &'a str,
    pub root_mount: &'a str,
    pub home_mount: &'a str,
    pub snapshots_enabled: bool,
    pub compression_enabled: bool,
}

/// Build the pooled ZFS commands, including snapshots and bootfs configuration.
pub fn plan_zfs_root(params: &ZfsPlanParams<'_>) -> Vec<DiskPlanStep> {
    let mut steps = Vec::new();
    steps.push(DiskPlanStep {
        description: "Create ZFS pool".into(),
        command: format!("zpool create -f {} {}", params.pool, params.pool_device),
    });
    if params.compression_enabled {
        steps.push(DiskPlanStep {
            description: "Enable LZ4 compression on pool".into(),
            command: format!("zfs set compression=lz4 {}", params.pool),
        });
    }
    steps.push(DiskPlanStep {
        description: "Create root dataset with legacy mount policy".into(),
        command: format!(
            "zfs create -o mountpoint=none -o canmount=off {}/ROOT",
            params.pool
        ),
    });
    steps.push(DiskPlanStep {
        description: "Create bootable ROOT/default dataset".into(),
        command: format!(
            "zfs create -o mountpoint={} -o canmount=noauto {}/ROOT/default",
            params.root_mount, params.pool
        ),
    });
    steps.push(DiskPlanStep {
        description: "Create home dataset".into(),
        command: format!(
            "zfs create -o mountpoint={} {}",
            params.home_mount, params.home_dataset
        ),
    });
    steps.push(DiskPlanStep {
        description: "Designate boot dataset".into(),
        command: format!("zpool set bootfs={} {}", params.root_dataset, params.pool),
    });
    steps.push(DiskPlanStep {
        description: "Mount ZFS root dataset".into(),
        command: format!("zfs mount {}", params.root_dataset),
    });
    steps.push(DiskPlanStep {
        description: "Ensure home mountpoint exists".into(),
        command: format!("mkdir -p {}", params.home_mount),
    });
    steps.push(DiskPlanStep {
        description: "Mount home dataset".into(),
        command: format!("zfs mount {}", params.home_dataset),
    });
    if params.snapshots_enabled {
        steps.push(DiskPlanStep {
            description: "Snapshot root dataset for rollback".into(),
            command: format!("zfs snapshot {}@installer", params.root_dataset),
        });
        steps.push(DiskPlanStep {
            description: "Snapshot home dataset for rollback".into(),
            command: format!("zfs snapshot {}@installer", params.home_dataset),
        });
    }
    steps
}
