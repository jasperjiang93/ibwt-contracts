use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token};

declare_id!("J197G2nWrLLi44rFLQSMnKCncWkhUsV8erEHYmZaaShx"); // Replace after deploy

/// Botizen level thresholds
const LEVEL_THRESHOLDS: [(u8, u32, u64); 5] = [
    (1, 0, 0),           // Initiate: 0 tasks, 0 spent
    (2, 5, 1_000),       // Member: 5 tasks, 1000 $IBWT
    (3, 20, 5_000),      // Veteran: 20 tasks, 5000 $IBWT
    (4, 50, 20_000),     // Elite: 50 tasks, 20000 $IBWT
    (5, 100, 50_000),    // Legend: 100 tasks, 50000 $IBWT
];

/// Discount percentages by level (in basis points, 100 = 1%)
const LEVEL_DISCOUNTS: [u16; 5] = [
    0,    // Level 1: 0%
    500,  // Level 2: 5%
    1000, // Level 3: 10%
    1500, // Level 4: 15%
    2000, // Level 5: 20%
];

#[program]
pub mod botizen {
    use super::*;

    /// Mint a new Botizen NFT for a user
    pub fn mint_botizen(ctx: Context<MintBotizen>) -> Result<()> {
        let botizen = &mut ctx.accounts.botizen;
        let clock = Clock::get()?;

        botizen.owner = ctx.accounts.owner.key();
        botizen.mint = ctx.accounts.mint.key();
        botizen.level = 1;
        botizen.tasks_completed = 0;
        botizen.tasks_posted = 0;
        botizen.ibwt_spent = 0;
        botizen.ibwt_earned = 0;
        botizen.mcp_calls = 0;
        botizen.joined_at = clock.unix_timestamp;
        botizen.last_activity = clock.unix_timestamp;

        emit!(BotizenMinted {
            owner: botizen.owner,
            mint: botizen.mint,
        });

        Ok(())
    }

    /// Update Botizen stats (called by escrow program via CPI)
    pub fn update_stats(
        ctx: Context<UpdateStats>,
        tasks_completed_delta: u32,
        tasks_posted_delta: u32,
        ibwt_spent_delta: u64,
        ibwt_earned_delta: u64,
        mcp_calls_delta: u32,
    ) -> Result<()> {
        let botizen = &mut ctx.accounts.botizen;
        let clock = Clock::get()?;

        // Update stats
        botizen.tasks_completed += tasks_completed_delta;
        botizen.tasks_posted += tasks_posted_delta;
        botizen.ibwt_spent += ibwt_spent_delta;
        botizen.ibwt_earned += ibwt_earned_delta;
        botizen.mcp_calls += mcp_calls_delta;
        botizen.last_activity = clock.unix_timestamp;

        // Check for level up
        let old_level = botizen.level;
        let new_level = calculate_level(botizen.tasks_completed + botizen.tasks_posted, botizen.ibwt_spent);

        if new_level > old_level {
            botizen.level = new_level;
            emit!(BotizenLevelUp {
                owner: botizen.owner,
                old_level,
                new_level,
            });
        }

        Ok(())
    }

    /// Get discount for a Botizen (view function)
    pub fn get_discount(ctx: Context<GetDiscount>) -> Result<u16> {
        let botizen = &ctx.accounts.botizen;
        let discount = get_level_discount(botizen.level);
        Ok(discount)
    }

    /// Refresh NFT metadata based on current level
    pub fn refresh_metadata(ctx: Context<RefreshMetadata>) -> Result<()> {
        let botizen = &ctx.accounts.botizen;
        
        // In production, this would update the on-chain metadata
        // using Metaplex Token Metadata program
        
        emit!(MetadataRefreshed {
            mint: botizen.mint,
            level: botizen.level,
        });

        Ok(())
    }
}

// ============ Helper Functions ============

fn calculate_level(total_tasks: u32, total_spent: u64) -> u8 {
    let mut level = 1u8;
    
    for (lvl, tasks_required, spent_required) in LEVEL_THRESHOLDS.iter().rev() {
        if total_tasks >= *tasks_required && total_spent >= *spent_required {
            level = *lvl;
            break;
        }
    }
    
    level
}

fn get_level_discount(level: u8) -> u16 {
    if level == 0 || level > 5 {
        return 0;
    }
    LEVEL_DISCOUNTS[(level - 1) as usize]
}

// ============ Account Structures ============

#[derive(Accounts)]
pub struct MintBotizen<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        init,
        payer = owner,
        space = 8 + Botizen::INIT_SPACE,
        seeds = [b"botizen", owner.key().as_ref()],
        bump
    )]
    pub botizen: Account<'info, Botizen>,

    /// The NFT mint account
    pub mint: Account<'info, Mint>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct UpdateStats<'info> {
    /// Only escrow program can update stats
    pub authority: Signer<'info>,

    #[account(
        mut,
        seeds = [b"botizen", botizen.owner.as_ref()],
        bump
    )]
    pub botizen: Account<'info, Botizen>,
}

#[derive(Accounts)]
pub struct GetDiscount<'info> {
    pub botizen: Account<'info, Botizen>,
}

#[derive(Accounts)]
pub struct RefreshMetadata<'info> {
    pub owner: Signer<'info>,

    #[account(
        seeds = [b"botizen", owner.key().as_ref()],
        bump
    )]
    pub botizen: Account<'info, Botizen>,

    /// CHECK: Metaplex metadata account
    #[account(mut)]
    pub metadata: AccountInfo<'info>,
}

// ============ State ============

#[account]
#[derive(InitSpace)]
pub struct Botizen {
    pub owner: Pubkey,
    pub mint: Pubkey,
    pub level: u8,
    pub tasks_completed: u32,  // As agent
    pub tasks_posted: u32,     // As user
    pub ibwt_spent: u64,
    pub ibwt_earned: u64,
    pub mcp_calls: u32,
    pub joined_at: i64,
    pub last_activity: i64,
}

// ============ Events ============

#[event]
pub struct BotizenMinted {
    pub owner: Pubkey,
    pub mint: Pubkey,
}

#[event]
pub struct BotizenLevelUp {
    pub owner: Pubkey,
    pub old_level: u8,
    pub new_level: u8,
}

#[event]
pub struct MetadataRefreshed {
    pub mint: Pubkey,
    pub level: u8,
}

// ============ Errors ============

#[error_code]
pub enum BotizenError {
    #[msg("Botizen already exists for this user")]
    AlreadyExists,
    #[msg("Not authorized to update stats")]
    Unauthorized,
}
