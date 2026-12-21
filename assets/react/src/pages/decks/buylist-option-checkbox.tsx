export function BuylistOptionCheckbox({
  checked,
  label,
  onChange,
}: {
  checked: boolean
  label: string
  onChange: (checked: boolean) => void
}) {
  return (
    <label className="label inline-flex min-h-9 cursor-pointer justify-start gap-2 rounded-full border border-base-300 bg-base-100/60 px-3 py-1 text-base-content">
      <input
        type="checkbox"
        className="checkbox h-6 w-6"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span className="label-text text-xs">{label}</span>
    </label>
  )
}
