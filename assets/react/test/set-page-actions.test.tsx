import type { ReactNode } from "react"
import { cleanup, render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, test, vi } from "vitest"

const mocks = vi.hoisted(() => ({
  wantCalls: [] as Array<Record<string, unknown>>,
  collectionCalls: [] as Array<Record<string, unknown>>,
  refetchCalls: 0,
  wantError: null as Error | null,
}))

vi.mock("@tanstack/react-router", () => ({
  Link: ({ children, to }: { children: ReactNode; to: string }) => <a href={to}>{children}</a>,
  useNavigate: () => vi.fn(),
}))

vi.mock("motion/react", async () => {
  const actual = await vi.importActual<typeof import("motion/react")>("motion/react")
  return {
    ...actual,
    useReducedMotion: () => true,
  }
})

vi.mock("@apollo/client/react", () => ({
  useApolloClient: () => ({
    refetchQueries: () => {
      mocks.refetchCalls += 1
      return Promise.resolve([])
    },
  }),
  useMutation: (document: { definitions: Array<{ name?: { value?: string } }> }) => {
    const name = document.definitions[0]?.name?.value

    if (name === "CreateTradeWantFromCard") {
      return [
        async (options?: { variables?: Record<string, unknown> }) => {
          mocks.wantCalls.push(options?.variables ?? {})
          if (mocks.wantError) throw mocks.wantError
          return {
            data: {
              createTradeWant: {
                tradeWant: {
                  id: "want-1",
                  quantity: 1,
                  printing: { setCode: "fdn", collectorNumber: "1", imageUrl: null },
                },
              },
            },
          }
        },
        { loading: false },
      ]
    }

    if (name === "CreateCollectionItem") {
      return [
        async (options?: { variables?: Record<string, unknown>; onCompleted?: () => void }) => {
          mocks.collectionCalls.push(options?.variables ?? {})
          options?.onCompleted?.()
          return { data: {} }
        },
        { loading: false },
      ]
    }

    return [async () => ({ data: {} }), { loading: false }]
  },
  useQuery: (document: { definitions: Array<{ name?: { value?: string } }> }) => {
    const name = document.definitions[0]?.name?.value

    if (name === "CardSet") {
      return {
        data: {
          cardSet: {
            code: "fdn",
            name: "Foundations",
            releasedAt: "2024-11-15",
            setType: "core",
            iconUrl: "/scryfall-assets/sets/fdn.svg",
            cardCount: 2,
            ownedCount: 0,
            printings: [
              {
                id: "printing-bolt",
                scryfallId: "scryfall-bolt-fdn",
                setCode: "fdn",
                setName: "Foundations",
                collectorNumber: "1",
                rarity: "uncommon",
                finishes: ["nonfoil", "foil"],
                promo: false,
                promoTypes: [],
                frameEffects: [],
                borderColor: "black",
                fullArt: false,
                imageUrl: "https://example.test/bolt.jpg",
                backImageUrl: null,
                artCropUrl: null,
                imageUris: null,
                priceText: "$1.50",
                ownedCount: 0,
                card: {
                  id: "card-bolt",
                  name: "Lightning Bolt",
                  typeLine: "Instant",
                  manaCost: "{R}",
                },
              },
              {
                id: "printing-opt",
                scryfallId: "scryfall-opt-fdn",
                setCode: "fdn",
                setName: "Foundations",
                collectorNumber: "2",
                rarity: "common",
                finishes: ["nonfoil"],
                promo: false,
                promoTypes: [],
                frameEffects: [],
                borderColor: "black",
                fullArt: false,
                imageUrl: "https://example.test/opt.jpg",
                backImageUrl: null,
                artCropUrl: null,
                imageUris: null,
                priceText: "$0.25",
                ownedCount: 2,
                card: {
                  id: "card-opt",
                  name: "Opt",
                  typeLine: "Instant",
                  manaCost: "{U}",
                },
              },
            ],
          },
        },
        loading: false,
        error: undefined,
      }
    }

    if (name === "Cards") {
      return {
        data: {
          cards: {
            edges: [
              {
                node: {
                  id: "card-bolt",
                  name: "Lightning Bolt",
                  typeLine: "Instant",
                  printings: {
                    edges: [
                      {
                        node: {
                          id: "printing-bolt",
                          scryfallId: "scryfall-bolt-fdn",
                          setCode: "fdn",
                          setName: "Foundations",
                          collectorNumber: "1",
                          imageUrl: "https://example.test/bolt.jpg",
                          rarity: "uncommon",
                          priceText: "$1.50",
                          ownedCount: 0,
                          finishes: ["nonfoil", "foil"],
                        },
                      },
                    ],
                  },
                },
              },
            ],
          },
        },
        loading: false,
      }
    }

    if (name === "LocationPicker") {
      return {
        data: { locations: { edges: [] } },
        loading: false,
      }
    }

    return { data: undefined, loading: false }
  },
}))

import { ToastProvider } from "../src/components/ui/toast"
import { SetPage } from "../src/pages/sets/set-page"
import { DEFAULT_SET_SORT } from "../src/pages/sets/set-sort"

if (typeof window.matchMedia !== "function") {
  Object.defineProperty(window, "matchMedia", {
    writable: true,
    value: () => ({
      matches: true,
      media: "",
      onchange: null,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
    }),
  })
}

afterEach(() => {
  cleanup()
  mocks.wantCalls = []
  mocks.collectionCalls = []
  mocks.refetchCalls = 0
  mocks.wantError = null
})

function renderSetPage(view: "flip" | "grid" = "flip") {
  return render(
    <ToastProvider>
      <SetPage code="fdn" grouped sort={DEFAULT_SET_SORT} view={view} />
    </ToastProvider>,
  )
}

test("flip view adds the current printing to collection and wants", async () => {
  const user = userEvent.setup()
  renderSetPage("flip")

  await user.click(screen.getByRole("button", { name: "Add to wants" }))
  expect(mocks.wantCalls).toEqual([{ scryfallId: "scryfall-bolt-fdn", quantity: 1 }])
  expect(await screen.findByText("Lightning Bolt added to wants")).toBeInstanceOf(HTMLElement)

  await user.click(screen.getByRole("button", { name: "Add to collection" }))
  const dialog = await screen.findByRole("dialog", { name: "Add collection card" })
  expect(within(dialog).getByDisplayValue("Lightning Bolt")).toBeInstanceOf(HTMLInputElement)
  expect(within(dialog).getAllByText(/FDN · #1 · Foundations/).length).toBeGreaterThan(0)

  await user.click(within(dialog).getByRole("button", { name: "Add card" }))
  await waitFor(() => {
    expect(mocks.collectionCalls).toEqual([
      {
        input: {
          scryfallId: "printing-bolt",
          quantity: 1,
          condition: "near_mint",
          finish: "nonfoil",
          language: "en",
          locationId: null,
          notes: null,
          purchasePriceCents: null,
        },
      },
    ])
  })
  expect(mocks.refetchCalls).toBe(1)
})

test("grid view menu adds a printing to wants or opens Add to collection", async () => {
  const user = userEvent.setup()
  renderSetPage("grid")

  const actionButtons = screen.getAllByRole("button", { name: "Card actions" })
  await user.click(actionButtons[1])
  await user.click(await screen.findByRole("menuitem", { name: "Add to wants" }))

  expect(mocks.wantCalls).toEqual([{ scryfallId: "scryfall-opt-fdn", quantity: 1 }])
  expect(await screen.findByText("Opt added to wants")).toBeInstanceOf(HTMLElement)

  await user.click(actionButtons[0])
  await user.click(await screen.findByRole("menuitem", { name: "Add to collection" }))
  const dialog = await screen.findByRole("dialog", { name: "Add collection card" })
  expect(within(dialog).getByDisplayValue("Lightning Bolt")).toBeInstanceOf(HTMLInputElement)
})

test("up-close fullscreen view adds the viewed printing to wants and collection without changing card on arrow keys", async () => {
  const user = userEvent.setup()
  renderSetPage("flip")

  await user.click(screen.getByRole("button", { name: "View up close" }))
  const fullscreen = await screen.findByRole("dialog", { name: "Lightning Bolt" })

  await user.click(within(fullscreen).getByRole("button", { name: "Add to wants" }))
  expect(mocks.wantCalls).toEqual([{ scryfallId: "scryfall-bolt-fdn", quantity: 1 }])
  expect(await screen.findByText("Lightning Bolt added to wants")).toBeInstanceOf(HTMLElement)

  await user.click(within(fullscreen).getByRole("button", { name: "Add to collection" }))
  const addDialog = await screen.findByRole("dialog", { name: "Add collection card" })
  expect(within(addDialog).getByDisplayValue("Lightning Bolt")).toBeInstanceOf(HTMLInputElement)

  // Arrow keys while Add collection card is stacked above fullscreen must not
  // step the fullscreen dialog behind it to the next card.
  await user.keyboard("{ArrowRight}")
  await user.click(within(addDialog).getByRole("button", { name: "Cancel" }))
  expect(await screen.findByRole("dialog", { name: "Lightning Bolt" })).toBeInstanceOf(HTMLElement)
})
