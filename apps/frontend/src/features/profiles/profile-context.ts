import { createContext, useContext } from "react";
import type { ProfileSummary } from "./api";

interface ProfileContextValue {
  profile: ProfileSummary | undefined;
  profileCount: number;
  profiles: ProfileSummary[];
  addProfile: () => void;
  manageProfile: () => void;
  lockProfile: () => void;
  switchProfile: () => void;
  selectProfile: (profileId: string) => void;
  /** The profile is a user account, managed in Settings → My account. */
  userAccounts: boolean;
  refreshProfile: () => void;
}

export const ProfileContext = createContext<ProfileContextValue | null>(null);

export const useProfile = () => useContext(ProfileContext);
