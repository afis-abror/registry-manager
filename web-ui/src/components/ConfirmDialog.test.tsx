import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ConfirmDialog } from "./ConfirmDialog";

describe("ConfirmDialog", () => {
  it("stays disabled until the exact name is typed", async () => {
    const onConfirm = vi.fn();
    render(
      <ConfirmDialog open onOpenChange={() => {}} title="Delete prod?" description="Gone." confirmLabel="Delete" typeToConfirm="prod" onConfirm={onConfirm} />,
    );
    const button = screen.getByRole("button", { name: "Delete" });
    expect(button).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Confirmation"), "pro");
    expect(button).toBeDisabled();
    await userEvent.type(screen.getByLabelText("Confirmation"), "d");
    await userEvent.click(button);
    expect(onConfirm).toHaveBeenCalledOnce();
  });
});
