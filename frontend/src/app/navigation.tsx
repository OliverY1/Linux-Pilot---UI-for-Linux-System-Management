import { NavLink } from "react-router-dom";
import { version } from "../../package.json";
import {
  Activity,
  LayoutDashboard,
  Cpu,
  Users,
  UsersRound,
  KeyRound,
  FolderOpen,
  Boxes,
  ScrollText,
  Network,
  Shield,
  HardDrive,
  Package,
  KeySquare,
  Container,
  CalendarClock,
  SquareTerminal,
  ShieldCheck,
  Settings,
  Radar,
  ChevronDown,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
export const groups: {
  label: string;
  items: {
    path: string;
    label: string;
    icon: LucideIcon;
    description: string;
  }[];
}[] = [
  {
    label: "Status",
    items: [
      {
        path: "/",
        label: "Overview",
        icon: LayoutDashboard,
        description: "Current resource use, disks and sensors.",
      },
      {
        path: "/monitoring",
        label: "Monitoring",
        icon: Activity,
        description: "Resource history, per-core load and network interfaces.",
      },
      {
        path: "/processes",
        label: "Processes",
        icon: Cpu,
        description: "Running processes. Administrators can send signals.",
      },
    ],
  },
  {
    label: "Access and files",
    items: [
      {
        path: "/users",
        label: "Users",
        icon: Users,
        description: "Local Linux accounts.",
      },
      {
        path: "/groups",
        label: "Groups",
        icon: UsersRound,
        description: "Local groups and their members.",
      },
      {
        path: "/permissions",
        label: "Permissions",
        icon: KeyRound,
        description: "Mode, owner and ACLs in the managed directory.",
      },
      {
        path: "/files",
        label: "File Manager",
        icon: FolderOpen,
        description: "Files in the managed directory.",
      },
    ],
  },
  {
    label: "System",
    items: [
      {
        path: "/services",
        label: "Services",
        icon: Boxes,
        description:
          "systemd units. Administrators can control the allowed ones.",
      },
      {
        path: "/logs",
        label: "Logs",
        icon: ScrollText,
        description: "The systemd journal.",
      },
      {
        path: "/network",
        label: "Network",
        icon: Network,
        description: "Interfaces, addresses, routes and listening sockets.",
      },
      {
        path: "/firewall",
        label: "Firewall",
        icon: Shield,
        description: "Firewall status. Read-only.",
      },
      {
        path: "/storage",
        label: "Storage",
        icon: HardDrive,
        description: "Block devices, filesystems and capacity.",
      },
      {
        path: "/packages",
        label: "Packages",
        icon: Package,
        description: "Install, upgrade and remove APT packages.",
      },
      {
        path: "/ssh",
        label: "SSH",
        icon: KeySquare,
        description: "Selected OpenSSH server settings. Read-only.",
      },
      {
        path: "/docker",
        label: "Docker",
        icon: Container,
        description: "Containers, when LinuxPilot may read the Docker engine.",
      },
      {
        path: "/scheduler",
        label: "Scheduled Tasks",
        icon: CalendarClock,
        description: "systemd timers. Read-only.",
      },
      {
        path: "/terminal",
        label: "Terminal",
        icon: SquareTerminal,
        description: "Not available yet.",
      },
    ],
  },
  {
    label: "LinuxPilot",
    items: [
      {
        path: "/security",
        label: "Security",
        icon: ShieldCheck,
        description: "Configuration checks and the audit log.",
      },
      {
        path: "/settings",
        label: "Settings",
        icon: Settings,
        description: "Your account, sessions and monitoring preferences.",
      },
    ],
  },
];
export function Sidebar({ close }: { close?: () => void }) {
  return (
    <>
      <NavLink to="/" className="brand" onClick={close}>
        <Radar size={20} />
        LinuxPilot
      </NavLink>
      <nav aria-label="Main navigation">
        {groups.map((g) => (
          <details key={g.label} open>
            <summary>
              {g.label}
              <ChevronDown size={12} />
            </summary>
            {g.items.map((i) => (
              <NavLink
                onClick={close}
                key={i.path}
                to={i.path}
                end={i.path === "/"}
                className={({ isActive }) =>
                  `nav-link ${isActive ? "active" : ""}`
                }
              >
                <i.icon size={17} />
                <span>{i.label}</span>
              </NavLink>
            ))}
          </details>
        ))}
      </nav>
      <div className="sidebar-bottom">LinuxPilot {version}</div>
    </>
  );
}
