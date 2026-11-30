import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SearchSelect } from "./search-select";

describe("SearchSelect", () => {
  it("filters options and reports the chosen value", () => {
    const onChange = vi.fn();
    render(
      <SearchSelect
        value=""
        onValueChange={onChange}
        aria-label="Region"
        options={[
          { value: "ewr", label: "New Jersey (ewr)" },
          { value: "sgp", label: "Singapore (sgp)" },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("combobox", { name: "Region" }));
    fireEvent.change(screen.getByPlaceholderText("Search..."), {
      target: { value: "sing" },
    });

    expect(screen.getByText("Singapore (sgp)")).toBeInTheDocument();
    expect(screen.queryByText("New Jersey (ewr)")).not.toBeInTheDocument();

    fireEvent.click(screen.getByText("Singapore (sgp)"));
    expect(onChange).toHaveBeenCalledWith("sgp");
  });

  it("opens with the chosen option highlighted, not the first one", () => {
    render(
      <SearchSelect
        value="sjc"
        onValueChange={() => {}}
        aria-label="Region"
        options={[
          { value: "ewr", label: "New Jersey (ewr)" },
          { value: "sgp", label: "Singapore (sgp)" },
          { value: "sjc", label: "Silicon Valley (sjc)" },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("combobox", { name: "Region" }));

    const highlighted = screen.getAllByRole("option").filter((o) => o.getAttribute("aria-selected") === "true");
    expect(highlighted).toHaveLength(1);
    expect(highlighted[0]).toHaveTextContent("Silicon Valley (sjc)");
  });
});
