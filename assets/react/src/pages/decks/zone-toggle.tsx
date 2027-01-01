import { SegmentedControl, SegmentedControlItem } from "../../components/ui/toggle-group"
import { deckZoneDisplayLabel, type DeckZone } from "./deck-types"

// Compact segmented control for picking a deck zone, styled like the
// finish (NONFOIL/FOIL/ETCHED) toggle in CollectionFinishField.
export function ZoneToggle({
  disabled = false,
  onChange,
  value,
  zones,
}: {
  disabled?: boolean
  onChange: (zone: DeckZone) => void
  value: DeckZone
  zones: readonly DeckZone[]
}) {
  return (
    <SegmentedControl
      size="sm"
      tone="neutral"
      value={value}
      disabled={disabled}
      onValueChange={(zone) => onChange(zone as DeckZone)}
      className="flex flex-wrap"
    >
      {zones.map((zone) => (
        <SegmentedControlItem
          key={zone}
          value={zone}
          className="flex-1 px-2 font-black uppercase tracking-wide data-[state=on]:shadow-inner"
        >
          {deckZoneDisplayLabel(zone)}
        </SegmentedControlItem>
      ))}
    </SegmentedControl>
  )
}
