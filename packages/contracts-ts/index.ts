export interface Offer {
  artifact: Asset | null
  id: string
  output: unknown
  state: string
}
export interface Asset {
  bytes: number
  contentType: string
  id: string
  sha256: string
}
