import { useQuery } from "@apollo/client/react"
import { useEffect, useRef, useState } from "react"
import type { KeyboardEvent } from "react"
import { Input } from "../../components/ui/input"
import { graphql } from "../../gql"
import { cn } from "../../lib/utils"

const ARTIST_SUGGESTION_LIMIT = 8

export const ArtistSuggestionsDocument = graphql(`
  query ArtistSuggestions($q: String!, $limit: Int!) {
    artistSuggestions(q: $q, limit: $limit)
  }
`)

export function ArtistCombobox({
  onValueChange,
  value,
}: {
  onValueChange: (value: string) => void
  value: string
}) {
  const rootRef = useRef<HTMLDivElement>(null)
  const [debouncedText, setDebouncedText] = useState(value)
  const [open, setOpen] = useState(false)
  const [activeIndex, setActiveIndex] = useState(-1)
  const query = debouncedText.trim()
  const { data } = useQuery(ArtistSuggestionsDocument, {
    variables: { q: query, limit: ARTIST_SUGGESTION_LIMIT },
    skip: query.length <= 1,
  })
  const suggestions = data?.artistSuggestions ?? []
  const showSuggestions = open && value.trim().length > 1 && suggestions.length > 0

  useEffect(() => {
    const timeout = window.setTimeout(() => setDebouncedText(value), 200)
    return () => window.clearTimeout(timeout)
  }, [value])

  useEffect(() => {
    setActiveIndex(-1)
  }, [value, suggestions.length])

  useEffect(() => {
    function handlePointerDown(event: PointerEvent) {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false)
    }

    document.addEventListener("pointerdown", handlePointerDown)
    return () => document.removeEventListener("pointerdown", handlePointerDown)
  }, [])

  function selectArtist(artist: string) {
    onValueChange(artist)
    setOpen(false)
  }

  function handleKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Escape") {
      if (showSuggestions) event.preventDefault()
      setOpen(false)
      return
    }

    if (!showSuggestions) return

    if (event.key === "ArrowDown") {
      event.preventDefault()
      setActiveIndex((index) => (index + 1) % suggestions.length)
    } else if (event.key === "ArrowUp") {
      event.preventDefault()
      setActiveIndex((index) => (index <= 0 ? suggestions.length - 1 : index - 1))
    } else if (event.key === "Enter" && activeIndex >= 0) {
      event.preventDefault()
      selectArtist(suggestions[activeIndex])
    }
  }

  return (
    <div ref={rootRef} className="relative">
      <Input
        value={value}
        onChange={(event) => {
          onValueChange(event.target.value)
          setOpen(event.target.value.trim().length > 1)
        }}
        onFocus={() => setOpen(value.trim().length > 1)}
        onKeyDown={handleKeyDown}
        placeholder="Artist name"
        role="combobox"
        aria-label="Artist"
        aria-autocomplete="list"
        aria-expanded={showSuggestions}
        autoComplete="off"
      />
      {showSuggestions ? (
        <div
          className="absolute left-0 right-0 top-full z-50 mt-1 max-h-64 overflow-y-auto rounded-box border border-base-300 bg-base-100 p-1 shadow-2xl"
          role="listbox"
        >
          {suggestions.map((artist, index) => (
            <button
              key={artist}
              type="button"
              role="option"
              aria-selected={index === activeIndex}
              className={cn(
                "block w-full rounded-field px-3 py-2 text-left text-sm transition-colors",
                index === activeIndex ? "bg-primary text-primary-content" : "hover:bg-base-200",
              )}
              onPointerDown={(event) => {
                event.preventDefault()
                selectArtist(artist)
              }}
              onClick={() => selectArtist(artist)}
            >
              {artist}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  )
}
