/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** "1" in a build that shows the cloud AI settings and the send step (#72). Off by default. */
  readonly VITE_CLOUD_AI?: string;
}

/** The package version and the short git commit this build was made from (empty without git). */
declare const __MYCARLOS_VERSION__: string;
declare const __MYCARLOS_COMMIT__: string;
/** "evaluation" or "release": what this web build was made as (#728, vite.config.ts). */
declare const __MYCARLOS_BUILD_TYPE__: string;
