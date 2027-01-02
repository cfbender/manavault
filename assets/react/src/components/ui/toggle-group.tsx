import * as ToggleGroupPrimitive from "@radix-ui/react-toggle-group"
import type { ToggleGroupSingleProps } from "@radix-ui/react-toggle-group"
import { cva, type VariantProps } from "class-variance-authority"
import { createContext, useContext, type ComponentPropsWithoutRef } from "react"
import { cn } from "../../lib/utils"

/** Single-select segmented control. Radix supplies roving focus, arrow-key
 * navigation, and pressed-state semantics; visual style stays at call sites.
 * Radix allows deselecting the pressed item, so callers that need an
 * always-selected segment must ignore empty values in onValueChange. */
export function ToggleGroup({
  className,
  ...props
}: ComponentPropsWithoutRef<typeof ToggleGroupPrimitive.Root>) {
  return <ToggleGroupPrimitive.Root className={cn(className)} {...props} />
}

export function ToggleGroupItem({
  className,
  ...props
}: ComponentPropsWithoutRef<typeof ToggleGroupPrimitive.Item>) {
  return <ToggleGroupPrimitive.Item className={cn(className)} {...props} />
}

const segmentedControlVariants = cva(
  "segmented-control inline-flex items-stretch rounded-field border border-base-300 bg-base-100",
  {
    variants: {
      size: {
        md: "gap-1 p-1",
        sm: "gap-1 p-1",
        xs: "gap-0.5 p-0.5",
      },
    },
    defaultVariants: {
      size: "md",
    },
  },
)

const segmentedControlItemVariants = cva(
  "segmented-control-item inline-flex cursor-pointer items-center justify-center gap-1.5 whitespace-nowrap font-bold transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary disabled:pointer-events-none disabled:opacity-50 data-[state=off]:hover:bg-base-200 data-[state=off]:hover:text-base-content",
  {
    variants: {
      size: {
        md: "min-h-11 px-3.5 text-sm sm:min-h-[1.875rem]",
        sm: "min-h-11 px-3 text-xs sm:min-h-7",
        xs: "h-6 px-2.5 text-xs",
      },
      tone: {
        primary:
          "text-base-content/70 data-[state=on]:bg-primary data-[state=on]:text-primary-content dark:data-[state=on]:bg-[color-mix(in_oklch,var(--color-primary),var(--color-base-100)_22%)]",
        neutral:
          "text-base-content/65 data-[state=on]:bg-base-content data-[state=on]:text-base-100",
        accent:
          "text-base-content/70 data-[state=on]:bg-accent data-[state=on]:text-accent-content",
        custom: "data-[state=off]:text-base-content/65",
      },
    },
    defaultVariants: {
      size: "md",
      tone: "primary",
    },
  },
)

type SegmentedSize = NonNullable<VariantProps<typeof segmentedControlVariants>["size"]>
type SegmentedTone = NonNullable<VariantProps<typeof segmentedControlItemVariants>["tone"]>

const SegmentedControlContext = createContext<{ size: SegmentedSize; tone: SegmentedTone }>({
  size: "md",
  tone: "primary",
})

type SegmentedControlProps = Omit<ToggleGroupSingleProps, "type"> & {
  size?: SegmentedSize
  tone?: SegmentedTone
}

export function SegmentedControl({
  className,
  size = "md",
  tone = "primary",
  onValueChange,
  ...props
}: SegmentedControlProps) {
  return (
    <SegmentedControlContext.Provider value={{ size, tone }}>
      <ToggleGroupPrimitive.Root
        type="single"
        data-size={size}
        className={cn(segmentedControlVariants({ size }), className)}
        onValueChange={(next) => {
          if (next) onValueChange?.(next)
        }}
        {...props}
      />
    </SegmentedControlContext.Provider>
  )
}

type SegmentedControlItemProps = ComponentPropsWithoutRef<typeof ToggleGroupPrimitive.Item> & {
  tone?: SegmentedTone
}

export function SegmentedControlItem({ className, tone, ...props }: SegmentedControlItemProps) {
  const ctx = useContext(SegmentedControlContext)
  return (
    <ToggleGroupPrimitive.Item
      className={cn(
        segmentedControlItemVariants({ size: ctx.size, tone: tone ?? ctx.tone }),
        className,
      )}
      {...props}
    />
  )
}
