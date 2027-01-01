import { cleanup, render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, describe, expect, test, vi } from "vitest"
import { SegmentedControl, SegmentedControlItem } from "../src/components/ui/toggle-group"

afterEach(cleanup)

describe("SegmentedControl", () => {
  test("renders concentric radius classes for md and xs sizes", () => {
    const { rerender } = render(
      <SegmentedControl aria-label="View" value="a" onValueChange={vi.fn()}>
        <SegmentedControlItem value="a">Alpha</SegmentedControlItem>
        <SegmentedControlItem value="b">Beta</SegmentedControlItem>
      </SegmentedControl>,
    )

    const group = screen.getByRole("radiogroup", { name: "View" })
    expect(group.className).toContain("segmented-control")
    expect(group.className).toContain("rounded-field")
    expect(group.getAttribute("data-size")).toBe("md")
    const alpha = screen.getByRole("radio", { name: "Alpha" })
    expect(alpha.className).toContain("segmented-control-item")
    expect(alpha.className).toContain("whitespace-nowrap")

    rerender(
      <SegmentedControl aria-label="View" size="xs" value="a" onValueChange={vi.fn()}>
        <SegmentedControlItem value="a">Alpha</SegmentedControlItem>
        <SegmentedControlItem value="b">Beta</SegmentedControlItem>
      </SegmentedControl>,
    )

    expect(screen.getByRole("radiogroup", { name: "View" }).getAttribute("data-size")).toBe("xs")
  })

  test("ignores empty deselection and switches between segments", async () => {
    const user = userEvent.setup()
    const onValueChange = vi.fn()

    render(
      <SegmentedControl aria-label="Basis" value="a" onValueChange={onValueChange}>
        <SegmentedControlItem value="a">Alpha</SegmentedControlItem>
        <SegmentedControlItem value="b">Beta</SegmentedControlItem>
      </SegmentedControl>,
    )

    await user.click(screen.getByRole("radio", { name: "Alpha" }))
    expect(onValueChange).not.toHaveBeenCalled()

    await user.click(screen.getByRole("radio", { name: "Beta" }))
    expect(onValueChange).toHaveBeenCalledTimes(1)
    expect(onValueChange).toHaveBeenCalledWith("b")
  })
})
