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
    label: "WORKSPACE",
    items: [
      {
        path: "/",
        label: "Overview",
        icon: LayoutDashboard,
        description:
          "Your server at a glance. Live readings, directly from Linux.",
      },
      {
        path: "/monitoring",
        label: "Monitoring",
        icon: Activity,
        description: "Track resource usage and recent history.",
      },
      {
        path: "/processes",
        label: "Processes",
        icon: Cpu,
        description: "Inspect running processes and send controlled signals.",
      },
    ],
  },
  {
    label: "ACCESS & FILES",
    items: [
      {
        path: "/users",
        label: "Users",
        icon: Users,
        description: "Linux accounts from the operating system.",
      },
      {
        path: "/groups",
        label: "Groups",
        icon: UsersRound,
        description: "Inspect groups and manage regular memberships.",
      },
      {
        path: "/permissions",
        label: "Permissions",
        icon: KeyRound,
        description: "Inspect and change access within the managed file root.",
      },
      {
        path: "/files",
        label: "File Manager",
        icon: FolderOpen,
        description: "Browse and edit files in the configured directory.",
      },
    ],
  },
  {
    label: "SYSTEM",
    items: [
      {
        path: "/services",
        label: "Services",
        icon: Boxes,
        description: "Inspect systemd services and control permitted units.",
      },
      {
        path: "/logs",
        label: "Logs",
        icon: ScrollText,
        description: "Read journal entries available to this OS identity.",
      },
      {
        path: "/network",
        label: "Network",
        icon: Network,
        description: "Interfaces, addresses, routes, and listening sockets.",
      },
      {
        path: "/firewall",
        label: "Firewall",
        icon: Shield,
        description: "Inspect the installed firewall backend.",
      },
      {
        path: "/storage",
        label: "Storage",
        icon: HardDrive,
        description: "Block devices, filesystems, and capacity.",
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
        description: "Inspect selected OpenSSH configuration directives.",
      },
      {
        path: "/docker",
        label: "Docker",
        icon: Container,
        description:
          "Container inventory when local engine access is permitted.",
      },
      {
        path: "/scheduler",
        label: "Scheduled Tasks",
        icon: CalendarClock,
        description: "Inspect loaded systemd timer units.",
      },
      {
        path: "/terminal",
        label: "Terminal",
        icon: SquareTerminal,
        description: "Restricted browser terminal capability.",
      },
    ],
  },
  {
    label: "ADMINISTRATION",
    items: [
      {
        path: "/security",
        label: "Security",
        icon: ShieldCheck,
        description: "Deterministic security guidance and audit history.",
      },
      {
        path: "/settings",
        label: "Settings",
        icon: Settings,
        description:
          "Your Linux account, sessions, and monitoring preferences.",
      },
    ],
  },
];
export function Sidebar({ close }: { close?: () => void }) {
  return (
    <>
      <NavLink to="/" className="brand" onClick={close}>
        <Radar size={28} />
        Linux<span>Pilot</span>
      </NavLink>
      <div className="sidebar-caption">SERVER WORKSPACE</div>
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
      <div className="sidebar-bottom">
        <span className="status-dot" />
        Single host · Local control<small>LinuxPilot {version}</small>
      </div>
    </>
  );
}
