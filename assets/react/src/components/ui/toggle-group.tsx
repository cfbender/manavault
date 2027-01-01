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
  "segmented-control-item inline-flex cursor-pointer items-center justify-center gap-1.5 whitespace-nowrap font-bold transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary disabled:pointer-events-none disabled:opacity-50",
  {
    variants: {
      size: {
        md: "min-h-10 px-3.5 text-sm sm:min-h-[1.875rem]",
        sm: "min-h-7 px-3 text-xs",
        xs: "h-6 px-2.5 text-xs",
      },
      tone: {
        primary:
          "text-base-content/70 hover:bg-base-200 hover:text-base-content data-[state=on]:bg-primary data-[state=on]:text-primary-content data-[state=on]:hover:bg-primary",
        neutral:
          "text-base-content/65 hover:bg-base-200 hover:text-base-content data-[state=on]:bg-base-content data-[state=on]:text-base-100 data-[state=on]:hover:bg-base-content",
        accent:
          "text-base-content/70 hover:bg-base-200 hover:text-base-content data-[state=on]:bg-accent data-[state=on]:text-accent-content data-[state=on]:hover:bg-accent",
        custom: "text-base-content/65 hover:bg-base-200 hover:text-base-content",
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
