import { ListFilter, Search } from "lucide-react"
import type { FormEvent } from "react"
import { CardNameSearchField } from "../../components/card-name-search-field"
import { SortDropdown } from "../../components/sort-dropdown"
import { Button } from "../../components/ui/button"
import { CATALOG_SORT_OPTIONS, type CatalogSort } from "./sort"

export function CardSearchForm({
  activeFilterCount,
  onFilterClick,
  onSortChange,
  q,
  setQ,
  onSearch,
  sort,
}: {
  activeFilterCount: number
  onFilterClick: () => void
  onSortChange: (sort: CatalogSort) => void
  q: string
  setQ: (value: string) => void
  onSearch: (value?: string) => void
  sort: CatalogSort
}) {
  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    onSearch(q)
  }

  return (
    <form
      onSubmit={handleSubmit}
      className="control-toolbar mb-7 grid gap-2 rounded-box border border-base-300 bg-base-100 p-4 shadow-sm sm:grid-cols-2 min-[56rem]:grid-cols-[1fr_auto_auto_auto]"
    >
      <div className="sm:col-span-2 min-[56rem]:col-span-1">
        <CardNameSearchField
          name="q"
          aria-label="Search cards by name or Scryfall syntax"
          value={q}
          onValueChange={setQ}
          onClear={() => onSearch("")}
          onSuggestionSelect={onSearch}
          placeholder="Card name"
        />
      </div>
      <SortDropdown options={CATALOG_SORT_OPTIONS} sort={sort} onSortChange={onSortChange} />
      <Button type="button" variant="outline" className="relative" onClick={onFilterClick}>
        <ListFilter className="h-4 w-4" />
        Filter
        {activeFilterCount ? (
          <span className="badge badge-primary badge-sm absolute -right-2 -top-2 min-w-5">
            {activeFilterCount}
          </span>
        ) : null}
      </Button>
      <Button type="submit" className="sm:col-span-2 min-[56rem]:col-span-1">
        <Search className="h-4 w-4" />
        Search
      </Button>
    </form>
  )
}
