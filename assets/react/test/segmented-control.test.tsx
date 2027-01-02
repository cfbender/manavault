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
    expect(alpha.className).toContain("min-h-11")
    expect(alpha.className).toContain("sm:min-h-[1.875rem]")
    expect(alpha.className).toContain(
      "dark:data-[state=on]:bg-[color-mix(in_oklch,var(--color-primary),var(--color-base-100)_22%)]",
    )

    rerender(
      <SegmentedControl aria-label="View" size="sm" value="a" onValueChange={vi.fn()}>
        <SegmentedControlItem value="a">Alpha</SegmentedControlItem>
        <SegmentedControlItem value="b">Beta</SegmentedControlItem>
      </SegmentedControl>,
    )

    const smAlpha = screen.getByRole("radio", { name: "Alpha" })
    expect(smAlpha.className).toContain("min-h-11")
    expect(smAlpha.className).toContain("sm:min-h-7")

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

  test("scopes inactive hover classes to data-state=off for custom tone", () => {
    render(
      <SegmentedControl aria-label="Finish" tone="custom" value="nonfoil" onValueChange={vi.fn()}>
        <SegmentedControlItem value="nonfoil" className="bg-base-content text-base-100">
          Nonfoil
        </SegmentedControlItem>
        <SegmentedControlItem value="foil">Foil</SegmentedControlItem>
      </SegmentedControl>,
    )

    const nonfoil = screen.getByRole("radio", { name: "Nonfoil" })
    const classes = nonfoil.className.split(/\s+/)
    expect(nonfoil.getAttribute("data-state")).toBe("on")
    expect(classes).toContain("bg-base-content")
    expect(classes).toContain("text-base-100")
    expect(classes).toContain("data-[state=off]:hover:bg-base-200")
    expect(classes).toContain("data-[state=off]:hover:text-base-content")
    expect(classes).not.toContain("hover:bg-base-200")
    expect(classes).not.toContain("hover:text-base-content")
  })
})
