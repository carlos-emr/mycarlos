import {
  createContext,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from "react";
import type { BuildType } from "../buildTypeRule";

// Whether the app shows itself as an evaluation build (#728): the synthetic-data banner on the
// unlock, set-up and library screens, and "Evaluation build" on the Open-source notices page.
// The web build and the Rust build each read the build switch (src/buildTypeRule.ts,
// src-tauri/build_type.rs). If they disagree, evaluation wins once the app has answered: a release
// UI over an evaluation binary, or the reverse, keeps the warning. Until the app answers (one
// runtime_info call at start), or if it cannot, the web build decides. Assuming evaluation then
// would flash the banner on every release start, and `npm run tauri build` gives both halves the
// same environment, so a release UI over an evaluation binary is not expected.

/** What this web build was made as. A build without the define (none today) is an evaluation build. */
export const WEB_BUILD_TYPE: BuildType =
  typeof __MYCARLOS_BUILD_TYPE__ === "string" &&
  __MYCARLOS_BUILD_TYPE__ === "release"
    ? "release"
    : "evaluation";

/** Evaluation when either side says so. `native` is null until the app answers, or when it cannot. */
export function isEvaluationBuild(
  web: BuildType,
  native: BuildType | null,
): boolean {
  return web === "evaluation" || native === "evaluation";
}

/** True in an evaluation build. Outside a provider: what the web build says. */
export const EvaluationBuildContext = createContext<boolean>(
  isEvaluationBuild(WEB_BUILD_TYPE, null),
);

export function useEvaluationBuild(): boolean {
  return useContext(EvaluationBuildContext);
}

/** Asks the app what it was built as, once, and gives every screen below the combined answer. */
export function EvaluationBuildProvider({
  bridge,
  children,
}: {
  bridge: { buildType?(): Promise<BuildType | null> };
  children: ReactNode;
}) {
  const [native, setNative] = useState<BuildType | null>(null);
  useEffect(() => {
    if (!bridge.buildType) return;
    let live = true;
    bridge
      .buildType()
      .then((answer) => {
        if (live) setNative(answer);
      })
      .catch(() => {
        // Not told: the web build decides.
      });
    return () => {
      live = false;
    };
  }, [bridge]);
  return (
    <EvaluationBuildContext.Provider
      value={isEvaluationBuild(WEB_BUILD_TYPE, native)}
    >
      {children}
    </EvaluationBuildContext.Provider>
  );
}
