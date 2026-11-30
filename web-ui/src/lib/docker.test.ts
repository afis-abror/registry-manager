import { describe, expect, it } from "vitest";
import { loginFromConfig, shellQuote } from "./docker";

describe("loginFromConfig", () => {
  it("decodes the base64 auth of the first host", () => {
    const login = loginFromConfig({ auths: { "sjc.vultrcr.com": { auth: btoa("robot$ci:p:ss") } } });
    expect(login).toEqual({ host: "sjc.vultrcr.com", username: "robot$ci", password: "p:ss" });
  });

  it("returns null when there is nothing usable", () => {
    expect(loginFromConfig({})).toBeNull();
    expect(loginFromConfig({ auths: { h: { auth: btoa("nocolon") } } })).toBeNull();
  });
});

describe("shellQuote", () => {
  it("survives single quotes and dollar signs", () => {
    expect(shellQuote("it's")).toBe(`'it'\\''s'`);
    expect(shellQuote("robot$ci")).toBe("'robot$ci'");
  });
});
