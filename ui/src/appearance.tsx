import React, { createContext, useContext } from 'react';
import type { ThemeId } from './themes';

export interface AppearanceState {
  theme: ThemeId;
  uiSounds: boolean;
}

const AppearanceContext = createContext<AppearanceState>({
  theme: 'light',
  uiSounds: true,
});

export function AppearanceProvider({
  value,
  children,
}: {
  value: AppearanceState;
  children: React.ReactNode;
}) {
  return <AppearanceContext.Provider value={value}>{children}</AppearanceContext.Provider>;
}

export function useAppearance(): AppearanceState {
  return useContext(AppearanceContext);
}
