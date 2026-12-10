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
export interface FileList {
  path: string;
  root: string;
  entries: FileEntry[];
  truncated: boolean;
}
export interface Settings {
  sample_seconds: number;
  retention_days: number;
  version: string;
  bind: string;
  public_origin: string;
  file_root: string;
  secure_cookies: boolean;
}
export interface Audit {
  id: number;
  timestamp: number;
  actor: string | null;
  action: string;
  target: string | null;
  outcome: string;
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
  | { operation: "chmod"; path: string; mode: number }
  | { operation: "chown"; path: string; uid: number; gid: number }
  | { operation: "set_acl"; path: string; entries: AclEntry[] }
  | {
      operation: "packages";
      action: PackageAction;
      packages: string[];
      /** Removals the administrator saw in the preview; nothing else may go. */
      allow_removals: string[];
    };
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
