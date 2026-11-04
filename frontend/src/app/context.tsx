import { createContext, useContext, type ReactNode } from "react";
import type { Auth } from "../types/api";
export const SessionContext = createContext<{
  auth: Auth;
  refresh: () => void;
}>({ auth: null as unknown as Auth, refresh: () => {} });
export function useSession() {
  return useContext(SessionContext);
}
export function Allowed({
  permission,
  children,
}: {
  permission: string;
  children: ReactNode;
}) {
  const { auth } = useSession();
  return auth.permissions.includes(permission) ? children : null;
}
export function useAllowed(p: string) {
  return useSession().auth.permissions.includes(p);
}
