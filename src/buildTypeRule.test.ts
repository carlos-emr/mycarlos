import { describe, expect, it } from "vitest";
import table from "../src-tauri/testdata/build-type-cases.json";
import { BUILD_TYPE_VARIABLE, resolveBuildType } from "./buildTypeRule";
import { WEB_BUILD_TYPE, isEvaluationBuild } from "./native/buildType";

// The build switch (#728). Rust runs the same table (src-tauri/build_type.rs), so the web build and
// the Rust build cannot come to read MYCARLOS_BUILD_TYPE differently: change one rule and the other
// side's test, or this one, fails.

describe("the build switch, as the web build reads it (#728)", () => {
  it("reads the variable Rust reads", () => {
    expect(table.variable).toBe(BUILD_TYPE_VARIABLE);
  });

  it("resolves every shared case as Rust does", () => {
    expect(table.cases.length).toBeGreaterThanOrEqual(4);
    for (const testCase of table.cases) {
      const run = () => resolveBuildType(testCase.value);
      if ("error" in testCase && testCase.error) {
        expect(run, JSON.stringify(testCase.value)).toThrow(
          BUILD_TYPE_VARIABLE,
        );
      } else {
        expect(run(), JSON.stringify(testCase.value)).toBe(
          "buildType" in testCase ? testCase.buildType : undefined,
        );
      }
    }
  });

  it("is an evaluation build by default, and this test build was made by the same rule", () => {
    expect(resolveBuildType(undefined)).toBe("evaluation");
    expect(resolveBuildType(__MYCARLOS_BUILD_TYPE__)).toBe(WEB_BUILD_TYPE);
  });

  it("shows evaluation whenever the web build or the app says evaluation", () => {
    expect(isEvaluationBuild("evaluation", null)).toBe(true);
    expect(isEvaluationBuild("evaluation", "release")).toBe(true);
    expect(isEvaluationBuild("release", "evaluation")).toBe(true);
    expect(isEvaluationBuild("release", null)).toBe(false);
    expect(isEvaluationBuild("release", "release")).toBe(false);
  });
});
