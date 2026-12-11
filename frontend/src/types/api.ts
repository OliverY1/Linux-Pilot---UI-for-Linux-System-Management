/** The signed-in Linux account and its access in this session. */
export interface Auth {
  username: string;
  uid: number;
  /** Member of an administrator group (sudo) when it signed in. */
  can_administer: boolean;
  /** Administrative access is on for this session. */
  administrator: boolean;
  permissions: string[];
  csrf: string;
}
export interface AuthStatus {
  authentication: "linux";
  helper_available: boolean;
}
export interface Metrics {
  timestamp: number;
  hostname: string;
  os: string;
  kernel: string;
  architecture: string;
  cpu_model: string;
  cpu_percent: number;
  cores: number[];
  memory_used: number;
  memory_total: number;
  swap_used: number;
  swap_total: number;
  uptime: number;
  load: number[];
  process_count: number;
  disks: Disk[];
  networks: Network[];
  temperatures: { label: string; celsius: number | null }[];
}
export interface Disk {
  name: string;
  mount: string;
  filesystem: string;
  total: number;
  available: number;
}
export interface Network {
  name: string;
  received_per_second: number;
  transmitted_per_second: number;
  mac: string;
  received_total: number;
  transmitted_total: number;
}
export interface Process {
  pid: number;
  parent: number | null;
  name: string;
  user: string | null;
  uid?: number | null;
  username?: string | null;
  cpu: number;
  memory: number;
  executable: string | null;
  start_time: number;
  status: string;
}
export interface LinuxUser {
  name: string;
  uid: number;
  gid: number;
  description: string;
  home: string;
  shell: string;
  system: boolean;
  password_status: string;
  /** Member of an administrator group (sudo on Debian). */
  administrator: boolean;
}
export interface Group {
  name: string;
  gid: number;
  members: string[];
}
export interface Service {
  name: string;
  description: string;
  load: string;
  active: string;
  sub: string;
}
export interface FileEntry {
  name: string;
  directory: boolean;
  symlink: boolean;
  size: number;
  mode: string;
  uid: number;
  gid: number;
  /** Last modification, Unix seconds. */
  modified?: number;
}
export type FileScope = "home" | "managed";
export interface FileList {
  path: string;
  root: string;
  scope?: FileScope;
  entries: FileEntry[];
  truncated: boolean;
}
export interface AuditSinkStatus {
  file_configured: boolean;
  file_path: string | null;
  syslog_enabled: boolean;
  errors: number;
  last_error: string | null;
}
export interface AuditVerification {
  valid: boolean;
  total_entries: number;
  chained_entries: number;
  legacy_entries: number;
  head_hash: string | null;
  pruned_anchor: string | null;
  broken_at_id: number | null;
  reason: string | null;
  sink?: AuditSinkStatus;
}
export interface Settings {
  sample_seconds: number;
  retention_days: number;
  version: string;
  bind: string;
  public_origin: string;
  file_root: string;
  secure_cookies: boolean;
  trusted_proxies?: string[];
  log_format?: "text" | "json";
  audit_sink?: AuditSinkStatus;
}
export interface Audit {
  id: number;
  timestamp: number;
  actor: string | null;
  action: string;
  target: string | null;
  outcome: string;
  prev_hash?: string | null;
  entry_hash?: string | null;
}
export interface OperationJob {
  id: string;
  actor: string;
  permission: string;
  operation: string;
  target: string;
  status: string;
  code: string | null;
  message: string | null;
  created_at: number;
  finished_at: number | null;
  /** Package transactions: the transient systemd unit and its output. */
  transaction?: string | null;
  output?: string | null;
}
export interface LogEntry {
  timestamp: string;
  unit: string | null;
  priority: string;
  message: string;
  cursor?: string | null;
}
export interface Logs {
  entries: LogEntry[];
  limit: number;
  scope: string;
  has_more?: boolean;
  next_cursor?: string | null;
  newest_cursor?: string | null;
}
export interface Capabilities {
  permissions: string[];
  username: string;
  administrator: boolean;
  can_administer: boolean;
  privileged_operations: string;
  disabled: Record<string, string>;
}
export type RecordValue = Record<string, JsonValue>;
export type JsonValue =
  string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue };
export type AclSubjectType = "user" | "group" | "mask" | "other";
export interface AclEntry {
  subject_type: AclSubjectType;
  subject?: string | null;
  read: boolean;
  write: boolean;
  execute: boolean;
}
export interface SshKeyEntry {
  key_type: string;
  preview: string;
  comment: string | null;
  line: string;
}
export type Operation =
  | { operation: "create_user"; username: string }
  | { operation: "lock_user"; username: string; locked: boolean }
  | {
      operation: "modify_user";
      username: string;
      shell?: string;
      comment?: string;
    }
  | { operation: "set_user_expiry"; username: string; expire_date?: string }
  | { operation: "delete_user"; username: string; remove_home: boolean }
  | { operation: "set_password"; username: string; password: string }
  | { operation: "list_ssh_keys"; username: string }
  | { operation: "add_ssh_key"; username: string; public_key: string }
  | { operation: "remove_ssh_key"; username: string; public_key: string }
  | { operation: "set_administrator"; username: string; enabled: boolean }
  | { operation: "create_group"; name: string }
  | { operation: "rename_group"; name: string; new_name: string }
  | { operation: "delete_group"; name: string }
  | { operation: "group_member"; group: string; username: string; add: boolean }
  | {
      operation: "service";
      name: string;
      action: "start" | "stop" | "restart" | "reload" | "enable" | "disable";
    }
  | {
      operation: "signal";
      pid: number;
      start_time: number;
      signal: "terminate" | "kill" | "hangup";
    }
  | { operation: "chmod"; path: string; mode: number; recursive?: boolean }
  | {
      operation: "chown";
      path: string;
      uid: number;
      gid: number;
      recursive?: boolean;
    }
  | {
      operation: "set_acl";
      path: string;
      entries: AclEntry[];
      recursive?: boolean;
    }
  | {
      operation: "packages";
      action: PackageAction;
      packages: string[];
      /** Removals the administrator saw in the preview; nothing else may go. */
      allow_removals: string[];
    }
  | {
      operation: "set_package_hold";
      package: string;
      hold: boolean;
    }
  | {
      operation: "configure_unattended_upgrades";
      config: UnattendedUpgradesConfig;
    }
  | {
      operation: "set_apt_source";
      file: string;
      enabled: boolean;
    }
  | {
      operation: "storage_mount";
      target: string;
      action: StorageMountAction;
    }
  | {
      operation: "firewall";
      change: FirewallChange;
      rollback_seconds?: number;
    }
  | {
      operation: "ssh_config";
      settings: SshConfigUpdate;
      rollback_seconds?: number;
    }
  | {
      operation: "network";
      change: NetworkChange;
      rollback_seconds?: number;
    }
  | {
      operation: "network_profile";
      profile: NetworkProfileSpec;
      delete?: boolean;
      rollback_seconds?: number;
    }
  | {
      operation: "confirm_rollback";
      domain: RollbackDomain;
      id: string;
    }
  | {
      operation: "revert_rollback";
      domain: RollbackDomain;
      id: string;
    }
  | {
      operation: "docker_container";
      container: string;
      action: DockerAction;
    }
  | {
      operation: "docker_logs";
      container: string;
      tail: number;
    }
  | {
      operation: "scheduler_upsert";
      job: ScheduledJobSpec;
    }
  | {
      operation: "scheduler_action";
      name: string;
      action: SchedulerJobAction;
    };
export type DockerAction =
  "start" | "stop" | "restart" | "pause" | "unpause" | "remove";
export interface DockerContainer {
  id: string;
  short_id: string;
  name: string;
  image: string;
  state: string;
  status: string;
  ports: string;
  created_at: string;
  running_for: string;
}
export interface DockerImage {
  id: string;
  repository: string;
  tag: string;
  size: string;
  created_since: string;
}
export interface DockerVolume {
  name: string;
  driver: string;
  mountpoint: string;
}
export interface DockerNetwork {
  id: string;
  name: string;
  driver: string;
  scope: string;
}
export interface DockerStatus {
  installed: boolean | null;
  running: boolean;
  version?: string;
  containers: DockerContainer[];
  images: DockerImage[];
  volumes: DockerVolume[];
  networks: DockerNetwork[];
  management: boolean;
  helper_available?: boolean;
  reason?: string;
}
export interface DockerLogsResponse {
  container: string;
  tail: number;
  output: string;
  truncated: boolean;
}
export type SchedulerJobAction = "enable" | "disable" | "run_now" | "delete";
export interface ScheduledJobSpec {
  name: string;
  description: string;
  user: string;
  on_calendar: string;
  command: string;
  args: string[];
  working_dir?: string | null;
  persistent: boolean;
  enabled: boolean;
}
export interface TimerEntry {
  name: string;
  description: string;
  active: string;
  sub: string;
  enabled: string;
  unit: string;
  next_run: string | null;
  last_run: string | null;
  persistent: boolean;
  schedule: string;
  managed: boolean;
  job_name: string | null;
  spec?: ScheduledJobSpec;
}
export interface SchedulerStatus {
  timers: TimerEntry[];
  management: boolean;
  helper_available?: boolean;
}
export interface FileRevisionMeta {
  id: number;
  path: string;
  sha256: string;
  size: number;
  actor: string;
  action: string;
  created_at: number;
}
export interface FileRevisionDetail extends FileRevisionMeta {
  is_utf8: boolean;
  content?: string | null;
}
export interface FileRevisionsResponse {
  path?: string | null;
  dir?: string | null;
  revisions: FileRevisionMeta[];
}
export type RollbackDomain = "firewall" | "ssh" | "network" | "network_profile";
export type PersistentNetworkBackend =
  "netplan" | "systemd_networkd" | "ifupdown" | "network_manager" | "unknown";
export interface NetworkProfileSpec {
  interface: string;
  dhcp4: boolean;
  dhcp6: boolean;
  addresses: string[];
  gateway4?: string | null;
  gateway6?: string | null;
  nameservers: string[];
  search_domains: string[];
  mtu?: number | null;
}
export interface ManagedNetworkProfile {
  interface: string;
  backend: PersistentNetworkBackend;
  file_path: string;
  content: string;
  spec?: NetworkProfileSpec | null;
}
export interface NetworkProfilesResponse {
  backend: PersistentNetworkBackend;
  writable_persistence: boolean;
  unsupported_reason?: string | null;
  managed_dir?: string | null;
  profiles: ManagedNetworkProfile[];
  management: boolean;
  helper_available?: boolean;
  reason?: string | null;
  pending_rollback: PendingRollback | null;
}
export interface NetworkProfilePreview {
  backend: PersistentNetworkBackend;
  file_path: string;
  rendered?: string | null;
  previous?: string | null;
  changed: boolean;
  warnings: string[];
  helper_available?: boolean;
}
export interface PendingRollback {
  id: string;
  domain: RollbackDomain;
  summary: string;
  created_at: number;
  deadline: number;
  timeout_seconds: number;
}
export type NetworkChange =
  | { action: "set_link_state"; interface: string; up: boolean }
  | { action: "set_mtu"; interface: string; mtu: number }
  | { action: "add_address"; interface: string; cidr: string }
  | { action: "delete_address"; interface: string; cidr: string }
  | {
      action: "add_route";
      destination: string;
      gateway?: string;
      interface: string;
      metric?: number;
    }
  | {
      action: "delete_route";
      destination: string;
      gateway?: string;
      interface: string;
      metric?: number;
    };
export interface NetworkAddress {
  family: string;
  local: string;
  prefixlen: number;
  scope?: string;
  dynamic?: boolean;
  cidr: string;
  removable: boolean;
}
export interface NetworkInterface {
  ifname: string;
  operstate: string;
  admin_up?: boolean;
  mtu?: number;
  address?: string;
  link_type?: string;
  flags?: string[];
  protected: boolean;
  addr_info: NetworkAddress[];
}
export interface NetworkRoute {
  family: string;
  dst: string;
  gateway?: string | null;
  dev: string;
  protocol?: string;
  scope?: string;
  metric?: number | null;
  prefsrc?: string | null;
  removable: boolean;
}
export interface NetworkDns {
  nameservers: string[];
  search: string[];
  raw: string;
}
export interface NetworkStatus {
  installed: boolean;
  management: boolean;
  helper_available?: boolean;
  persistence_backend?: string;
  runtime_only_note?: string;
  reason?: string;
  default_rollback_seconds?: number;
  min_rollback_seconds?: number;
  max_rollback_seconds?: number;
  pending_rollback: PendingRollback | null;
  interfaces: NetworkInterface[];
  routes: NetworkRoute[];
  dns: NetworkDns;
  listeners: string;
}
export type FirewallRuleAction = "allow" | "deny" | "reject" | "limit";
export type FirewallDirection = "in" | "out";
export type FirewallProtocol = "any" | "tcp" | "udp";
export type FirewallDefaultPolicy = "allow" | "deny" | "reject";
export type FirewallLogging = "off" | "low" | "medium" | "high" | "full";
export type FirewallChange =
  | { action: "enable" }
  | { action: "disable" }
  | {
      action: "set_defaults";
      incoming: FirewallDefaultPolicy;
      outgoing: FirewallDefaultPolicy;
    }
  | { action: "set_logging"; level: FirewallLogging }
  | {
      action: "add_rule";
      rule_action: FirewallRuleAction;
      direction: FirewallDirection;
      port: string;
      protocol: FirewallProtocol;
      from?: string;
      comment?: string;
    }
  | { action: "delete_rule"; number: number };
export interface FirewallRule {
  number: number;
  to: string;
  action: string;
  direction: string;
  from: string;
  v6: boolean;
  comment?: string;
}
export interface FirewallDefaults {
  incoming: string;
  outgoing: string;
  routed: string;
}
export interface FirewallStatus {
  installed: boolean | null;
  backend: string;
  active: boolean;
  ipv6?: boolean;
  defaults?: FirewallDefaults;
  logging?: string;
  rules?: FirewallRule[];
  added_rules?: string[];
  raw_status?: string;
  management: boolean;
  helper_available?: boolean;
  reason?: string;
  pending_rollback: PendingRollback | null;
}
export type PermitRootLogin =
  "yes" | "no" | "prohibit_password" | "forced_commands_only";
export interface SshConfigUpdate {
  port?: number | null;
  permit_root_login?: PermitRootLogin | null;
  password_authentication?: boolean | null;
  pubkey_authentication?: boolean | null;
  permit_empty_passwords?: boolean | null;
  max_auth_tries?: number | null;
  login_grace_time?: number | null;
  x11_forwarding?: boolean | null;
  allow_users?: string[] | null;
  allow_groups?: string[] | null;
}
export interface EffectiveSshConfig {
  ports: number[];
  permit_root_login: string;
  password_authentication: boolean;
  pubkey_authentication: boolean;
  permit_empty_passwords: boolean;
  max_auth_tries: number;
  login_grace_time: number;
  x11_forwarding: boolean;
  allow_users: string[];
  allow_groups: string[];
}
export interface SshStatus {
  installed: boolean;
  source?: string;
  managed_file?: string;
  managed_exists?: boolean;
  dropin_supported?: boolean;
  dropin_files?: string[];
  match_blocks?: boolean;
  service_unit?: string | null;
  service_active?: boolean;
  socket_activated?: boolean;
  effective?: EffectiveSshConfig | null;
  effective_error?: string | null;
  managed?: SshConfigUpdate;
  directives?: string[];
  warning?: string;
  reason?: string;
  management: boolean;
  helper_available?: boolean;
  pending_rollback: PendingRollback | null;
}
export type PackageAction =
  "refresh" | "upgrade" | "install" | "remove" | "purge" | "repair";
export interface PackageUpdate {
  name: string;
  current: string;
  candidate: string;
  origin: string;
  security: boolean;
}
export interface PackageUpdates {
  updates: PackageUpdate[];
  total: number;
  security_count: number;
  source: string;
  /** Unix time of the newest package list, or null. */
  lists_updated: number | null;
  reboot_required: boolean;
  reboot_packages: string[];
  /** An earlier dpkg run stopped before it finished. */
  interrupted: boolean;
  /** Why APT could not simulate an upgrade, if it could not. */
  error: string | null;
  /** The helper policy allows package transactions. */
  management: boolean;
}
export interface PackagePreview {
  action: string;
  packages: string[];
  install_or_upgrade: PackageUpdate[];
  remove: { name: string; current: string }[];
  security_count: number;
  summary: string;
  /** Protected packages the transaction would remove: it will be refused. */
  protected: string[];
  output: string;
}
export interface AptSource {
  file: string;
  path: string;
  format: "list" | "deb822";
  enabled: boolean;
  protected: boolean;
  uris: string[];
  suites: string[];
  components: string[];
  signed_by: string | null;
  keyring_exists: boolean | null;
}
export interface AptSourcesResponse {
  sources: AptSource[];
  management: boolean;
}
export type UnattendedOriginsMode = "security_only" | "all_updates";
export interface UnattendedUpgradesConfig {
  enabled: boolean;
  origins_mode: UnattendedOriginsMode;
  auto_reboot: boolean;
  auto_reboot_time?: string | null;
  remove_unused_dependencies: boolean;
  remove_unused_kernel_packages: boolean;
  autoclean_interval_days: number;
}
export interface PackageHoldsResponse {
  holds: string[];
  installed: boolean;
  management: boolean;
}
export interface UnattendedUpgradesStatus {
  installed: boolean;
  enabled: boolean;
  managed_file: string;
  managed_exists: boolean;
  config: UnattendedUpgradesConfig;
  timer_active: boolean;
  management: boolean;
  reason?: string | null;
  effective_summary?: string[];
}
export type StorageMountAction = "mount" | "unmount" | "remount_ro" | "fstrim";
export interface BlockDevice {
  name: string;
  kname?: string;
  type: string;
  size: number | string;
  fstype?: string | null;
  uuid?: string | null;
  label?: string | null;
  mountpoints?: (string | null)[];
  model?: string | null;
  serial?: string | null;
  ro?: boolean | number;
  rm?: boolean | number;
  tran?: string | null;
  "disc-gran"?: number | string | null;
  children?: BlockDevice[];
}
export interface FstabEntry {
  source: string;
  target: string;
  fstype: string;
  options: string;
  dump: number;
  pass: number;
  protected: boolean;
}
export interface MountEntry {
  source: string;
  target: string;
  fstype: string;
  options: string;
  read_only: boolean;
  protected: boolean;
}
export interface SwapEntry {
  filename: string;
  kind: string;
  size_bytes: number;
  used_bytes: number;
  priority: number;
}
export interface SmartHealth {
  device: string;
  model?: string | null;
  serial?: string | null;
  passed?: boolean | null;
  temperature_c?: number | null;
  power_on_hours?: number | null;
  wear_percent?: number | null;
  reallocated_sectors?: number | null;
}
export interface StorageStatus {
  devices: { blockdevices?: BlockDevice[] };
  fstab: FstabEntry[];
  mounts: MountEntry[];
  swaps?: SwapEntry[];
  swap: string;
  raid: string;
  smart_available: boolean;
  smart: SmartHealth[];
  management: boolean;
  helper_available?: boolean;
}
export interface TerminalStatus {
  enabled: boolean;
  idle_seconds: number;
  helper_available: boolean;
}
export interface BackupChange {
  key: string;
  current: JsonValue;
  incoming: JsonValue;
  changed: boolean;
}
export interface BackupValidation {
  valid: boolean;
  changes: BackupChange[];
  warnings: string[];
  restorable_keys: string[];
}
export interface BackupRestoreResult {
  ok: boolean;
  applied: {
    sample_seconds: number;
    retention_days: number;
  };
}
export interface TotpStatus {
  enabled: boolean;
  pending: boolean;
  recovery_codes_remaining: number;
  verified_at: number | null;
}
export interface TotpSetup {
  secret: string;
  otpauth_uri: string;
}
export interface TotpConfirmResult {
  enabled: boolean;
  recovery_codes: string[];
}
export interface TotpRecoveryResult {
  recovery_codes: string[];
}
