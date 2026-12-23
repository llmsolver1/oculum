import { expect, test } from "bun:test";
import { problems, read, uses } from "../layers";

test("the crates of this repository keep to their layers", () => {
  expect(problems(read(`${import.meta.dir}/../..`))).toEqual([]);
});

test("a renderer that needs a judge, and the app that needs a maker, are found", () => {
  expect(problems({ "oculum-soft": "[dependencies]\noculum-look.workspace = true\n" })).toHaveLength(1);
  expect(problems({ oculum: "[dependencies]\noculum-bake = { path = \"../oculum-bake\" }\n" })).toHaveLength(1);
  expect(problems({ "oculum-new": "" })[0]).toContain("no layer");
});

test("tests may use anything, and target sections count", () => {
  expect(uses("[dev-dependencies]\noculum-look.workspace = true\n")).toEqual([]);
  expect(uses("[target.'cfg(unix)'.dependencies]\noculum-soft.workspace = true\n")).toEqual(["oculum-soft"]);
  expect(uses("[dependencies.oculum-mesh]\nworkspace = true\n")).toEqual(["oculum-mesh"]);
});
