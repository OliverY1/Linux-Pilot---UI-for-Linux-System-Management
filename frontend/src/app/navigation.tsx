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
        description:
          "Server health, system identity, updates, services and filesystems.",
      },
      {
        path: "/monitoring",
        label: "Monitoring",
        icon: Activity,
        description:
          "Historical CPU, memory, network and load charts, per-core usage and sensors.",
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
        description:
          "Browse and edit files in your Linux home directory or the managed area.",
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
        description:
          "Interfaces, addresses, MTU, static routes, DNS and listening sockets with timed rollback.",
      },
      {
        path: "/firewall",
        label: "Firewall",
        icon: Shield,
        description: "UFW rules, defaults and logging with timed rollback.",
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
        description:
          "Effective OpenSSH settings and managed drop-in overrides with timed rollback.",
      },
      {
        path: "/docker",
        label: "Docker",
        icon: Container,
        description:
          "Docker containers, images, volumes, networks and opt-in container control.",
      },
      {
        path: "/scheduler",
        label: "Scheduled Tasks",
        icon: CalendarClock,
        description:
          "systemd timers and hardened LinuxPilot-managed user jobs.",
      },
      {
        path: "/terminal",
        label: "Terminal",
        icon: SquareTerminal,
        description: "Interactive non-root login shell with idle timeout.",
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
