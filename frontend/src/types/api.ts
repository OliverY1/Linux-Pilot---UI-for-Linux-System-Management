export interface Auth {
  id: string;
  username: string;
  role: string;
  permissions: string[];
  csrf: string;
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
export interface Account {
  id: string;
  username: string;
  role: string;
  disabled: boolean;
  created_at: number;
}
export interface Audit {
  id: number;
  timestamp: number;
  actor: string | null;
  action: string;
  target: string | null;
  outcome: string;
}
export interface Logs {
  entries: {
    timestamp: string;
    unit: string | null;
    priority: string;
    message: string;
  }[];
  limit: number;
  scope: string;
}
export interface Capabilities {
  permissions: string[];
  actor_id: string;
  privileged_operations: string;
  disabled: Record<string, string>;
}
export type JsonValue =
  string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue };
export type Operation =
  | { operation: "create_user"; username: string }
  | { operation: "lock_user"; username: string; locked: boolean }
  | { operation: "set_password"; username: string; password: string }
  | { operation: "create_group"; name: string }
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
  | { operation: "chmod"; path: string; mode: number };
