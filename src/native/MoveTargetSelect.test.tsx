import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import { createRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { translate } from "../i18n";
// Registers `toHaveHumanTextContent`.
import "../test/humanText";
import type { VaultFolder } from "../vault";
import {
  MoveTargetSelect,
  moveTargetValue,
  parseMoveTarget,
  type MoveTarget,
} from "./MoveTargetSelect";

// Where a document goes (a person's records or one of their folders): one person lists their folders as
// the sidebar does, several people get a group each. Names and ids are FAKE.
const folder = (profileId: string, id: string, name: string): VaultFolder => ({
  id,
  profileId,
  parentId: null,
  name,
  createdAtMs: 1,
});
const AVERY: MoveTarget = {
  profileId: "p-avery",
  name: "FAKE Avery Example",
  folders: [
    folder("p-avery", "f-letters", "FAKE Letters"),
    folder("p-avery", "f-scans", "FAKE Scans"),
  ],
};
const BLAIR: MoveTarget = {
  profileId: "p-blair",
  name: "FAKE Blair Example",
  folders: [folder("p-blair", "f-forms", "FAKE Forms")],
};

describe("the move target's value", () => {
  it("joins the person and the folder, with no folder for the person's records", () => {
    expect(moveTargetValue("p-avery", "f-letters")).toBe("p-avery|f-letters");
    expect(moveTargetValue("p-avery", null)).toBe("p-avery|");
  });

  it("reads them back, giving null where there is no folder", () => {
    expect(parseMoveTarget("p-avery|f-letters")).toEqual({
      profileId: "p-avery",
      folderId: "f-letters",
    });
    expect(parseMoveTarget("p-avery|")).toEqual({
      profileId: "p-avery",
      folderId: null,
    });
    expect(parseMoveTarget("p-avery")).toEqual({
      profileId: "p-avery",
      folderId: null,
    });
  });

  it("round-trips every target the select offers", () => {
    for (const target of [AVERY, BLAIR])
      for (const id of [null, ...target.folders.map((f) => f.id)])
        expect(parseMoveTarget(moveTargetValue(target.profileId, id))).toEqual({
          profileId: target.profileId,
          folderId: id,
        });
  });
});

describe("the move target select", () => {
  afterEach(cleanup);

  const render1 = (
    props: Partial<Parameters<typeof MoveTargetSelect>[0]> = {},
  ) => {
    const onChange = vi.fn();
    render(
      <MoveTargetSelect
        label="FAKE Move to"
        targets={[AVERY]}
        value={moveTargetValue(AVERY.profileId, null)}
        onChange={onChange}
        {...props}
      />,
    );
    return {
      onChange,
      select: screen.getByRole("combobox", { name: "FAKE Move to" }),
    };
  };

  it("lists one person's records first, then their folders, with no groups", () => {
    const { select } = render1();
    const options = within(select).getAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual([
      "My records",
      "FAKE Letters",
      "FAKE Scans",
    ]);
    expect(options.map((o) => (o as HTMLOptionElement).value)).toEqual([
      "p-avery|",
      "p-avery|f-letters",
      "p-avery|f-scans",
    ]);
    expect(within(select).queryAllByRole("group")).toHaveLength(0);
    expect(select).toHaveValue("p-avery|");
  });

  it("gives each of several people a group named for them, with their records first", () => {
    const { select } = render1({
      targets: [AVERY, BLAIR],
      value: "p-blair|f-forms",
    });
    const groups = within(select).getAllByRole("group");
    expect(groups.map((g) => g.getAttribute("label"))).toEqual([
      AVERY.name,
      BLAIR.name,
    ]);
    const blairOptions = within(groups[1]!).getAllByRole("option");
    // With several people, the person's records are named for the person, not "My records".
    expect(blairOptions[0]!).toHaveHumanTextContent(
      translate("en", "interface.person.records", { name: BLAIR.name }),
    );
    expect(blairOptions[1]!.textContent).toBe("FAKE Forms");
    expect(blairOptions.map((o) => (o as HTMLOptionElement).value)).toEqual([
      "p-blair|",
      "p-blair|f-forms",
    ]);
    expect(select).toHaveValue("p-blair|f-forms");
  });

  it("offers a first empty choice for where the document stays, when given", () => {
    const { select } = render1({ current: "FAKE Shared with me", value: "" });
    const first = within(select).getAllByRole("option")[0] as HTMLOptionElement;
    expect(first.textContent).toBe("FAKE Shared with me");
    expect(first.value).toBe("");
    expect(select).toHaveValue("");
  });

  it("offers no such choice when none is given", () => {
    const { select } = render1();
    expect(
      within(select)
        .getAllByRole("option")
        .some((o) => (o as HTMLOptionElement).value === ""),
    ).toBe(false);
  });

  it("reports the chosen value, and is disabled when told to be", () => {
    const { select, onChange } = render1();
    fireEvent.change(select, { target: { value: "p-avery|f-scans" } });
    expect(onChange).toHaveBeenCalledWith("p-avery|f-scans");
    cleanup();
    const second = render1({ disabled: true });
    expect(second.select).toBeDisabled();
  });

  it("hands its select to a ref", () => {
    const ref = createRef<HTMLSelectElement>();
    render1({ ref });
    expect(ref.current).toBe(
      screen.getByRole("combobox", { name: "FAKE Move to" }),
    );
  });
});
