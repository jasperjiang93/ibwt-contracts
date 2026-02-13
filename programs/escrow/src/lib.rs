use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};

declare_id!("APXEbSj1hvyzL1gXh5QstKv47xLtU2CraVcsQjwtixfr");

#[program]
pub mod escrow {
    use super::*;

    /// Lock funds when user accepts a bid
    pub fn lock_funds(
        ctx: Context<LockFunds>,
        task_id: [u8; 32],
        amount: u64,
        deadline: i64,
    ) -> Result<()> {
        let escrow = &mut ctx.accounts.escrow;
        let clock = Clock::get()?;

        require!(deadline > clock.unix_timestamp, EscrowError::InvalidDeadline);

        // Transfer tokens to escrow vault
        let cpi_accounts = Transfer {
            from: ctx.accounts.user_token_account.to_account_info(),
            to: ctx.accounts.escrow_token_account.to_account_info(),
            authority: ctx.accounts.user.to_account_info(),
        };
        let cpi_ctx = CpiContext::new(ctx.accounts.token_program.to_account_info(), cpi_accounts);
        token::transfer(cpi_ctx, amount)?;

        // Initialize escrow state
        escrow.task_id = task_id;
        escrow.user = ctx.accounts.user.key();
        escrow.agent = ctx.accounts.agent.key();
        escrow.mint = ctx.accounts.mint.key();
        escrow.amount = amount;
        escrow.deadline = deadline;
        escrow.review_deadline = 0;
        escrow.status = TaskStatus::Locked;
        escrow.created_at = clock.unix_timestamp;
        escrow.bump = ctx.bumps.escrow;

        emit!(TaskLocked {
            task_id,
            user: ctx.accounts.user.key(),
            agent: ctx.accounts.agent.key(),
            amount,
        });

        Ok(())
    }

    /// Agent submits result, starts 48h review period
    pub fn submit_result(ctx: Context<SubmitResult>) -> Result<()> {
        let escrow = &mut ctx.accounts.escrow;
        let clock = Clock::get()?;

        require!(
            escrow.status == TaskStatus::Locked,
            EscrowError::InvalidStatus
        );
        require!(
            ctx.accounts.agent.key() == escrow.agent,
            EscrowError::NotAgent
        );

        escrow.status = TaskStatus::PendingReview;
        escrow.review_deadline = clock.unix_timestamp + (48 * 60 * 60);

        emit!(ResultSubmitted {
            task_id: escrow.task_id,
            review_deadline: escrow.review_deadline,
        });

        Ok(())
    }

    /// User approves result — 100% payment to agent, close escrow
    pub fn approve(ctx: Context<Approve>) -> Result<()> {
        require!(
            ctx.accounts.escrow.status == TaskStatus::PendingReview,
            EscrowError::InvalidStatus
        );
        require!(
            ctx.accounts.user.key() == ctx.accounts.escrow.user,
            EscrowError::NotUser
        );

        let task_id = ctx.accounts.escrow.task_id;
        let signer_seeds: &[&[&[u8]]] = &[&[
            b"escrow",
            task_id.as_ref(),
            &[ctx.accounts.escrow.bump],
        ]];

        pda_transfer(
            &ctx.accounts.escrow_token_account,
            &ctx.accounts.agent_token_account,
            ctx.accounts.escrow.to_account_info(),
            &ctx.accounts.token_program,
            signer_seeds,
            ctx.accounts.escrow.amount,
        )?;

        emit!(TaskCompleted { task_id });

        Ok(())
    }

    /// User declines result — 100% refund to user, close escrow
    pub fn decline(ctx: Context<Decline>) -> Result<()> {
        require!(
            ctx.accounts.escrow.status == TaskStatus::PendingReview,
            EscrowError::InvalidStatus
        );
        require!(
            ctx.accounts.user.key() == ctx.accounts.escrow.user,
            EscrowError::NotUser
        );

        let task_id = ctx.accounts.escrow.task_id;
        let signer_seeds: &[&[&[u8]]] = &[&[
            b"escrow",
            task_id.as_ref(),
            &[ctx.accounts.escrow.bump],
        ]];

        pda_transfer(
            &ctx.accounts.escrow_token_account,
            &ctx.accounts.user_token_account,
            ctx.accounts.escrow.to_account_info(),
            &ctx.accounts.token_program,
            signer_seeds,
            ctx.accounts.escrow.amount,
        )?;

        emit!(TaskDeclined { task_id });

        Ok(())
    }

    /// Auto-release after 48h with no response — 100% to agent, close escrow
    pub fn auto_release(ctx: Context<AutoRelease>) -> Result<()> {
        let clock = Clock::get()?;

        require!(
            ctx.accounts.escrow.status == TaskStatus::PendingReview,
            EscrowError::InvalidStatus
        );
        require!(
            clock.unix_timestamp > ctx.accounts.escrow.review_deadline,
            EscrowError::ReviewPeriodNotOver
        );

        let task_id = ctx.accounts.escrow.task_id;
        let signer_seeds: &[&[&[u8]]] = &[&[
            b"escrow",
            task_id.as_ref(),
            &[ctx.accounts.escrow.bump],
        ]];

        pda_transfer(
            &ctx.accounts.escrow_token_account,
            &ctx.accounts.agent_token_account,
            ctx.accounts.escrow.to_account_info(),
            &ctx.accounts.token_program,
            signer_seeds,
            ctx.accounts.escrow.amount,
        )?;

        emit!(TaskAutoReleased { task_id });

        Ok(())
    }

    /// User cancels after agent misses deadline — 100% refund, close escrow
    pub fn cancel(ctx: Context<Cancel>) -> Result<()> {
        let clock = Clock::get()?;

        require!(
            ctx.accounts.escrow.status == TaskStatus::Locked,
            EscrowError::InvalidStatus
        );
        require!(
            ctx.accounts.user.key() == ctx.accounts.escrow.user,
            EscrowError::NotUser
        );
        require!(
            clock.unix_timestamp > ctx.accounts.escrow.deadline,
            EscrowError::DeadlineNotReached
        );

        let task_id = ctx.accounts.escrow.task_id;
        let signer_seeds: &[&[&[u8]]] = &[&[
            b"escrow",
            task_id.as_ref(),
            &[ctx.accounts.escrow.bump],
        ]];

        pda_transfer(
            &ctx.accounts.escrow_token_account,
            &ctx.accounts.user_token_account,
            ctx.accounts.escrow.to_account_info(),
            &ctx.accounts.token_program,
            signer_seeds,
            ctx.accounts.escrow.amount,
        )?;

        emit!(TaskCancelled { task_id });

        Ok(())
    }
}

// ============ Helper Functions ============

fn pda_transfer<'info>(
    from: &Account<'info, TokenAccount>,
    to: &Account<'info, TokenAccount>,
    authority: AccountInfo<'info>,
    token_program: &Program<'info, Token>,
    signer_seeds: &[&[&[u8]]],
    amount: u64,
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    let cpi_accounts = Transfer {
        from: from.to_account_info(),
        to: to.to_account_info(),
        authority,
    };
    let cpi_ctx = CpiContext::new_with_signer(
        token_program.to_account_info(),
        cpi_accounts,
        signer_seeds,
    );
    token::transfer(cpi_ctx, amount)
}

// ============ Account Structures ============

#[derive(Accounts)]
#[instruction(task_id: [u8; 32])]
pub struct LockFunds<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    /// CHECK: Agent wallet address
    pub agent: AccountInfo<'info>,

    #[account(
        init,
        payer = user,
        space = 8 + Escrow::INIT_SPACE,
        seeds = [b"escrow", task_id.as_ref()],
        bump
    )]
    pub escrow: Account<'info, Escrow>,

    pub mint: Account<'info, Mint>,

    #[account(
        mut,
        token::mint = mint,
    )]
    pub user_token_account: Account<'info, TokenAccount>,

    #[account(
        mut,
        token::mint = mint,
        token::authority = escrow,
    )]
    pub escrow_token_account: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct SubmitResult<'info> {
    pub agent: Signer<'info>,

    #[account(mut)]
    pub escrow: Account<'info, Escrow>,
}

#[derive(Accounts)]
pub struct Approve<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(
        mut,
        close = user,
    )]
    pub escrow: Account<'info, Escrow>,

    #[account(
        mut,
        token::mint = escrow.mint,
        token::authority = escrow,
    )]
    pub escrow_token_account: Account<'info, TokenAccount>,

    #[account(
        mut,
        token::mint = escrow.mint,
    )]
    pub agent_token_account: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct Decline<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(
        mut,
        close = user,
    )]
    pub escrow: Account<'info, Escrow>,

    #[account(
        mut,
        token::mint = escrow.mint,
        token::authority = escrow,
    )]
    pub escrow_token_account: Account<'info, TokenAccount>,

    #[account(
        mut,
        token::mint = escrow.mint,
    )]
    pub user_token_account: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct AutoRelease<'info> {
    /// CHECK: User to receive rent refund
    #[account(mut)]
    pub user: AccountInfo<'info>,

    #[account(
        mut,
        close = user,
        has_one = user,
    )]
    pub escrow: Account<'info, Escrow>,

    #[account(
        mut,
        token::mint = escrow.mint,
        token::authority = escrow,
    )]
    pub escrow_token_account: Account<'info, TokenAccount>,

    #[account(
        mut,
        token::mint = escrow.mint,
    )]
    pub agent_token_account: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct Cancel<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(
        mut,
        close = user,
    )]
    pub escrow: Account<'info, Escrow>,

    #[account(
        mut,
        token::mint = escrow.mint,
        token::authority = escrow,
    )]
    pub escrow_token_account: Account<'info, TokenAccount>,

    #[account(
        mut,
        token::mint = escrow.mint,
    )]
    pub user_token_account: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
}

// ============ State ============

#[account]
#[derive(InitSpace)]
pub struct Escrow {
    pub task_id: [u8; 32],
    pub user: Pubkey,
    pub agent: Pubkey,
    pub mint: Pubkey,
    pub amount: u64,
    pub deadline: i64,
    pub review_deadline: i64,
    pub status: TaskStatus,
    pub created_at: i64,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, PartialEq, Eq, InitSpace)]
pub enum TaskStatus {
    Locked,
    PendingReview,
    Completed,
    Refunded,
    Cancelled,
}

impl Default for TaskStatus {
    fn default() -> Self {
        TaskStatus::Locked
    }
}

// ============ Events ============

#[event]
pub struct TaskLocked {
    pub task_id: [u8; 32],
    pub user: Pubkey,
    pub agent: Pubkey,
    pub amount: u64,
}

#[event]
pub struct ResultSubmitted {
    pub task_id: [u8; 32],
    pub review_deadline: i64,
}

#[event]
pub struct TaskCompleted {
    pub task_id: [u8; 32],
}

#[event]
pub struct TaskDeclined {
    pub task_id: [u8; 32],
}

#[event]
pub struct TaskAutoReleased {
    pub task_id: [u8; 32],
}

#[event]
pub struct TaskCancelled {
    pub task_id: [u8; 32],
}

// ============ Errors ============

#[error_code]
pub enum EscrowError {
    #[msg("Invalid task status for this operation")]
    InvalidStatus,
    #[msg("Not the assigned agent")]
    NotAgent,
    #[msg("Not the task owner")]
    NotUser,
    #[msg("Review period has not ended yet")]
    ReviewPeriodNotOver,
    #[msg("Deadline must be in the future")]
    InvalidDeadline,
    #[msg("Agent deadline has not been reached yet")]
    DeadlineNotReached,
}
