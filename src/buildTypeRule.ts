// The build switch (#728): whether this is an evaluation build, made for synthetic data only, or a
// release build. One environment variable sets it for the whole build. vite.config.ts reads it here
// for the web UI (the `__MYCARLOS_BUILD_TYPE__` define), and src-tauri/build.rs reads it for Rust
// with the same rule (src-tauri/build_type.rs). Both rules are tested against one table,
// src-tauri/testdata/build-type-cases.json. Unset or empty is an evaluation build, so a build is an
// evaluation build unless a release job says otherwise; any other value stops the build.
//
// No globals or browser APIs here: vite.config.ts imports this file under Node.

/** The environment variable that sets the build type. */
export const BUILD_TYPE_VARIABLE = "MYCARLOS_BUILD_TYPE";

export type BuildType = "evaluation" | "release";

/** The build type `value` (the variable's value) asks for. Throws for anything it cannot be. */
export function resolveBuildType(value: string | null | undefined): BuildType {
  if (value === undefined || value === null || value === "")
    return "evaluation";
  if (value === "evaluation" || value === "release") return value;
  throw new Error(
    `${BUILD_TYPE_VARIABLE} must be "evaluation" or "release" (or unset, for evaluation), not ${JSON.stringify(value)}`,
  );
}
