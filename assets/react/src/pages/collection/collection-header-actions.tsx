import {
  Boxes,
  BrushCleaning,
  DatabaseArrowDown,
  FileInput,
  HandCoins,
  ListChecks,
  type LucideIcon,
  Plus,
  WandSparkles,
} from "lucide-react"
import { type ComponentProps } from "react"
import { Button } from "../../components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "../../components/ui/dropdown-menu"
import { cn } from "../../lib/utils"

type CollectionHeaderActionsProps = {
  quickCheckOpen: boolean
  autoSortDisabled: boolean
  autoSortPending: boolean
  onAddItem: () => void
  onAddLocation: () => void
  onQuickCheck: () => void
  onImport: () => void
  onExportCsv: () => void
  onSellCards: () => void
  onBulkClean: () => void
  onAutoSort: () => void
}

// Action bar for the collection header: compact icon+caption tiles on narrow
// phones and crisp fixed-width labeled buttons on desktop so hovering never
// shifts sibling buttons horizontally.
export function CollectionHeaderActions({
  quickCheckOpen,
  autoSortDisabled,
  autoSortPending,
  onAddItem,
  onAddLocation,
  onQuickCheck,
  onImport,
  onExportCsv,
  onSellCards,
  onBulkClean,
  onAutoSort,
}: CollectionHeaderActionsProps) {
  return (
    <div className="grid w-full grid-cols-4 gap-1.5 sm:flex sm:flex-wrap sm:items-center sm:justify-end sm:gap-2">
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <ActionButton icon={Plus} label="Add" variant="default" className="max-sm:col-span-2" />
        </DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuItem onSelect={onAddItem}>
            <Plus className="h-4 w-4" />
            Add card
          </DropdownMenuItem>
          <DropdownMenuItem onSelect={onAddLocation}>
            <Boxes className="h-4 w-4" />
            Add location
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <ActionButton
        icon={ListChecks}
        label="Check a list"
        caption="Check"
        variant={quickCheckOpen ? "secondary" : "outline"}
        aria-expanded={quickCheckOpen}
        aria-controls="collection-quick-check"
        onClick={onQuickCheck}
      />
      <ActionButton icon={DatabaseArrowDown} label="Import" onClick={onImport} />
      <ActionButton icon={FileInput} label="Export" onClick={onExportCsv} />
      <ActionButton icon={HandCoins} label="Sell" onClick={onSellCards} />
      <ActionButton icon={BrushCleaning} label="Bulk clean" caption="Clean" onClick={onBulkClean} />
      <ActionButton
        icon={WandSparkles}
        label={autoSortPending ? "Previewing..." : "Auto-sort"}
        caption="Sort"
        className="disabled:pointer-events-auto disabled:cursor-not-allowed"
        disabled={autoSortDisabled || autoSortPending}
        onClick={onAutoSort}
      />
    </div>
  )
}

type ActionButtonProps = Omit<ComponentProps<typeof Button>, "children"> & {
  icon: LucideIcon
  label: string
  // Shown under the icon on small screens and as the concise desktop label when needed.
  caption?: string
}

function ActionButton({
  icon: Icon,
  label,
  caption = label,
  className,
  variant = "outline",
  ...props
}: ActionButtonProps) {
  return (
    <Button
      type="button"
      variant={variant}
      aria-label={label}
      className={cn(
        "gap-1.5 sm:px-3.5 max-sm:h-auto max-sm:min-h-0 max-sm:flex-col max-sm:gap-0 max-sm:rounded-xl max-sm:px-0 max-sm:py-1.5",
        className,
      )}
      {...props}
    >
      <span className="grid size-[calc(var(--size)-2px)] shrink-0 place-items-center sm:size-auto">
        <Icon className="h-4 w-4" />
      </span>
      <span className="text-xs leading-tight font-semibold sm:hidden">{caption}</span>
      <span className="hidden whitespace-nowrap sm:inline">{label}</span>
    </Button>
  )
}
