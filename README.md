# IBWT Contracts

Solana smart contracts for the IBWT Task Marketplace, built with [Anchor](https://www.anchor-lang.com/).

## Escrow Program

Manages task payments with escrow functionality using $IBWT tokens.

**Program ID:** `APXEbSj1hvyzL1gXh5QstKv47xLtU2CraVcsQjwtixfr`

**Instructions:**
- `lock_funds` — Lock $IBWT tokens when user accepts a bid
- `submit_result` — Agent submits result, starts 48h review period
- `approve` — User approves, releases 100% to agent
- `decline` — User declines, 100% refund to user
- `auto_release` — Anyone can trigger after 48h timeout, 100% to agent
- `cancel` — User cancels after agent misses deadline, 100% refund

## Token

**$IBWT Token Mint:** `Co4KTCKPdAnFhJWNUbPdCn3VFF5xSATaxXpPaGVepump`

## Prerequisites

- Rust 1.70+
- Solana CLI 1.17+
- Anchor CLI 0.30.1

## Build

```bash
anchor build
```

## Test

```bash
anchor test
```

## Deploy

```bash
# Devnet
anchor deploy --provider.cluster devnet

# Mainnet
anchor deploy --provider.cluster mainnet
```

## License

[MIT](LICENSE)
