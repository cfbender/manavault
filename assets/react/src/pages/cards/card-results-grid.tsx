import { Link } from "@tanstack/react-router"
import { memo, useEffect, useRef, useState } from "react"
import { addToDeckAction, CardTile } from "../../components/card-tile"
import { CARD_WIDTH_DEFAULT_REM, cardSizeFromWidthRem, useCardSize } from "../../lib/card-size"
import {
  cardPageTransitionName,
  lastOpenedCard,
  markCardPageSource,
} from "../../lib/card-page-morph"
import { present } from "../../lib/utils"
import type { CardDeckTarget } from "./add-card-to-deck-dialog"

const GRID_GAP_PX = 24
const GRID_ROW_GAP_PX = 32
const DETAIL_EXTRA_HEIGHT_PX = 94

type CardSearchResult = {
  id: string
  oracleId: string
  name: string
  typeLine?: string | null
  printings?: Array<{
    id: string
    scryfallId: string
    setCode?: string | null
    setName?: string | null
    collectorNumber?: string | null
    imageUrl?: string | null
    rarity?: string | null
    priceText?: string | null
    ownedCount?: number | null
    finishes?: Array<string | null> | null
  } | null> | null
}

type CardSearchParams = {
  filters?: string
  q?: string
}

const CardResultItem = memo(function CardResultItem({
  card,
  onAddToDeck,
  onSelectCard,
  searchParams,
}: {
  card: CardSearchResult
  onAddToDeck: (target: CardDeckTarget) => void
  onSelectCard: (id: string) => void
  searchParams: CardSearchParams
}) {
  const printing = card.printings?.[0]
  return (
    <div>
      <CardTile
        pageMorphName={cardPageTransitionName(card.id)}
        pageMorphActive={card.id === lastOpenedCard()}
        imageUrl={printing?.imageUrl}
        menuActions={[
          addToDeckAction({
            onClick: () =>
              onAddToDeck({
                cardName: card.name,
                finish: (printing?.finishes || []).includes("nonfoil")
                  ? "nonfoil"
                  : printing?.finishes?.[0] || "nonfoil",
                finishes: printing?.finishes?.filter(present),
                preferredPrintingId: printing?.id,
                printings: card.printings?.filter(present),
                setCode: printing?.setCode,
                collectorNumber: printing?.collectorNumber,
              }),
          }),
        ]}
        count={printing?.ownedCount}
        countMin={1}
        name={
          <Link
            to="/cards/$id"
            params={{ id: card.id }}
            search={searchParams}
            viewTransition
            onClick={() => markCardPageSource(card.id)}
            className="inline-flex min-h-6 items-center rounded-sm hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/35"
          >
            {card.name}
          </Link>
        }
        overlayName={card.name}
        onSelect={() => onSelectCard(card.id)}
        primaryActionLabel={`View ${card.name}`}
        price={printing?.priceText}
        rarity={printing?.rarity}
        setCode={printing?.setCode}
        setLabel={`${printing?.setCode?.toUpperCase() || "?"} #${printing?.collectorNumber || "?"}`}
        setName={printing?.setName}
        showDetails
        typeLine={card.typeLine}
      />
    </div>
  )
})

export function CardResultsGrid({
  cards,
  onAddToDeck,
  onSelectCard,
  searchParams,
}: {
  cards: CardSearchResult[]
  onAddToDeck: (target: CardDeckTarget) => void
  onSelectCard: (id: string) => void
  searchParams: CardSearchParams
}) {
  const size = useCardSize()
  const containerRef = useRef<HTMLDivElement>(null)
  const [columns, setColumns] = useState(1)
  const [cardWidthPx, setCardWidthPx] = useState(size.widthPx)
  const [range, setRange] = useState({ startRow: 0, endRow: 8 })

  useEffect(() => {
    const container = containerRef.current
    if (!container) return

    const updateLayout = () => {
      const width = container.getBoundingClientRect().width
      const responsiveScale = size.widthRem / CARD_WIDTH_DEFAULT_REM
      const splitScreenWidth = Math.max(
        256 * responsiveScale,
        ((width - 2 * GRID_GAP_PX) / 3) * responsiveScale,
      )
      const columnTarget = Math.min(size.widthPx, splitScreenWidth)
      const nextColumns = Math.max(
        1,
        Math.floor((width + GRID_GAP_PX) / (columnTarget + GRID_GAP_PX)),
      )
      setColumns(nextColumns)
      setCardWidthPx(
        width > 0
          ? Math.min(size.widthPx, (width - (nextColumns - 1) * GRID_GAP_PX) / nextColumns)
          : size.widthPx,
      )
    }

    updateLayout()
    const observer = new ResizeObserver(updateLayout)
    observer.observe(container)
    return () => observer.disconnect()
  }, [size.widthPx, size.widthRem])

  const rowHeightPx = cardSizeFromWidthRem(cardWidthPx / 16).rowHeightPx + DETAIL_EXTRA_HEIGHT_PX
  const rowCount = Math.ceil(cards.length / columns)

  useEffect(() => {
    const scrollParent = document.querySelector(".app-shell-main")
    const scrollTarget = scrollParent || window
    let frame = 0

    const updateRange = () => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        const container = containerRef.current
        if (!container) return

        const rect = container.getBoundingClientRect()
        const viewportHeight = window.innerHeight
        const overscan = rowHeightPx * 3
        const visibleTop = Math.max(0, -rect.top - overscan)
        const visibleBottom = Math.min(rowCount * rowHeightPx, viewportHeight - rect.top + overscan)
        const startRow = Math.max(0, Math.floor(visibleTop / rowHeightPx))
        const endRow = Math.max(startRow + 1, Math.ceil(visibleBottom / rowHeightPx))

        setRange({ startRow, endRow })
      })
    }

    updateRange()
    scrollTarget.addEventListener("scroll", updateRange, { passive: true })
    window.addEventListener("resize", updateRange)

    return () => {
      cancelAnimationFrame(frame)
      scrollTarget.removeEventListener("scroll", updateRange)
      window.removeEventListener("resize", updateRange)
    }
  }, [columns, rowCount, rowHeightPx])

  const totalHeight = Math.max(0, rowCount * rowHeightPx - GRID_ROW_GAP_PX)
  const startIndex = range.startRow * columns
  const endIndex = Math.min(cards.length, range.endRow * columns)
  const visibleCards = cards.slice(startIndex, endIndex)

  return (
    <div ref={containerRef} className="relative w-full" style={{ height: totalHeight }}>
      <div
        className="grid justify-center gap-x-6 gap-y-8"
        style={{
          gridTemplateColumns: `repeat(auto-fill, minmax(min(${cardWidthPx}px, 100%), ${cardWidthPx}px))`,
          transform: `translateY(${range.startRow * rowHeightPx}px)`,
        }}
      >
        {visibleCards.map((card) => (
          <CardResultItem
            key={card.id}
            card={card}
            onAddToDeck={onAddToDeck}
            onSelectCard={onSelectCard}
            searchParams={searchParams}
          />
        ))}
      </div>
    </div>
  )
}
