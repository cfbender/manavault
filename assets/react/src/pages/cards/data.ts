import { graphql } from "../../gql"
import type { CardCollectionItemsQuery, CardEdhrecQuery, CardQuery } from "../../gql/graphql"

export const CardsDocument = graphql(`
  query Cards($q: String!, $limit: Int!, $sort: CardSort, $after: String) {
    cards(q: $q, first: $limit, after: $after, sort: $sort) {
      pageInfo {
        endCursor
        hasNextPage
      }
      edges {
        node {
          id
          oracleId
          name
          typeLine
          manaCost
          printings(first: 20) {
            pageInfo {
              endCursor
              hasNextPage
            }
            edges {
              node {
                id
                scryfallId
                setCode
                setName
                collectorNumber
                imageUrl
                rarity
                priceText
                ownedCount
                finishes
              }
            }
          }
        }
      }
    }
  }
`)

export const CardDeckOptionsDocument = graphql(`
  query CardDeckOptions {
    decks(first: 100) {
      pageInfo {
        endCursor
        hasNextPage
      }
      edges {
        node {
          id
          name
          format
          status
        }
      }
    }
  }
`)

export const AddCardToDeckDocument = graphql(`
  mutation AddCardToDeck($deckId: ID!, $input: DeckCardInput!) {
    addDeckCard(deckId: $deckId, input: $input) {
      deckCard {
        id
        quantity
        zone
        finish
        card {
          id
          oracleId
          name
        }
        preferredPrinting {
          id
          scryfallId
          setCode
          collectorNumber
          imageUrl
        }
      }
    }
  }
`)

export const CreateTradeWantFromCardDocument = graphql(`
  mutation CreateTradeWantFromCard($scryfallId: ID!, $quantity: Int) {
    createTradeWant(scryfallId: $scryfallId, quantity: $quantity) {
      tradeWant {
        id
        quantity
        printing {
          setCode
          collectorNumber
          imageUrl
        }
      }
    }
  }
`)

export const CardDocument = graphql(`
  query Card($id: ID!) {
    card(id: $id) {
      id
      oracleId
      name
      typeLine
      manaCost
      oracleText
      colorIdentity
      gameChanger
      edhrecRank
      edhrecCommanderRank
      edhrecSaltiness
      deckCategory
      deckThemes
      oracleTags {
        id
        slug
        label
        weight
        annotation
      }
      legalities {
        format
        status
      }
      rulings {
        source
        publishedAt
        comment
      }
      printings(first: 300) {
        pageInfo {
          endCursor
          hasNextPage
        }
        edges {
          node {
            id
            scryfallId
            setCode
            setName
            collectorNumber
            lang
            rarity
            artist
            ownedCount
            finishes
            imageUrl
            backImageUrl
            artCropUrl
            releasedAt
            prices
            priceText
          }
        }
      }
    }
  }
`)

export const CardEdhrecDocument = graphql(`
  query CardEdhrec($name: String!) {
    cardEdhrec(name: $name) {
      url
      sections {
        header
        tag
        cards {
          name
          scryfallId
          lift
          numDecks
          potentialDecks
          url
          card {
            id
            oracleId
            name
            typeLine
            primaryPrinting {
              id
              scryfallId
              imageUrl
            }
          }
        }
      }
    }
  }
`)

export const CardCollectionItemsDocument = graphql(`
  query CardCollectionItems($cardId: ID!) {
    collectionItemCount(filters: { cardId: $cardId })
    collectionItems(first: 100, filters: { cardId: $cardId }) {
      pageInfo {
        endCursor
        hasNextPage
      }
      edges {
        node {
          id
          quantity
          condition
          language
          finish
          notes
          forTrade
          forTradeQuantity
          priceText
          purchasePriceCents
          purchasePriceText
          valueGainText
          valueGainPercentText
          allocatedQuantity
          allocationDecks {
            quantity
            deck {
              id
              name
            }
          }
          location {
            id
            name
          }
          printing {
            id
            scryfallId
            setCode
            setName
            collectorNumber
            imageUrl
            artCropUrl
            rarity
            artist
            card {
              id
              oracleId
              name
              typeLine
            }
          }
        }
      }
    }
  }
`)

export type CardDetail = NonNullable<CardQuery["card"]>
export type CardEdhrecData = CardEdhrecQuery["cardEdhrec"]
export type CardEdhrecSection = CardEdhrecData["sections"][number]
export type CardEdhrecEntry = CardEdhrecSection["cards"][number]
export type CardRuling = NonNullable<CardDetail["rulings"]>[number]
type CardCollectionItemsEdge = NonNullable<
  NonNullable<CardCollectionItemsQuery["collectionItems"]["edges"]>[number]
>
export type CardCollectionItem = NonNullable<CardCollectionItemsEdge["node"]>
export type CardLegality = CardDetail["legalities"][number]

export const CARD_LEGALITY_FORMATS = [
  { key: "standard", label: "Standard" },
  { key: "alchemy", label: "Alchemy" },
  { key: "pioneer", label: "Pioneer" },
  { key: "historic", label: "Historic" },
  { key: "modern", label: "Modern" },
  { key: "brawl", label: "Brawl" },
  { key: "legacy", label: "Legacy" },
  { key: "competitivebrawl", label: "Comp. Brawl" },
  { key: "vintage", label: "Vintage" },
  { key: "timeless", label: "Timeless" },
  { key: "commander", label: "Commander" },
  { key: "pauper", label: "Pauper" },
  { key: "oathbreaker", label: "Oathbreaker" },
  { key: "penny", label: "Penny" },
] as const
