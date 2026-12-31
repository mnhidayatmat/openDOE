/// <reference types="vite/client" />

interface Window {
  /** Set by the desktop app. */
  opendoeDesktop?: true;
  /** The desktop app calls it before it quits. False if the last changes could not be saved. */
  opendoeFlush?: () => Promise<boolean>;
}
