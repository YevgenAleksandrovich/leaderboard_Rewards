#[program]
pub mod leaderboard_rewards {
    use super::*;

    pub fn register_contributor(
        ctx: Context<RegisterContributor>,
        github_username: String,
    ) -> Result<()> {
        ctx.accounts.contributor.set_inner(Contributor {
            wallet: ctx.accounts.user.key(),
            github_username,
            xp: 0,
            reward_claimed: false,
            bump: ctx.bumps.contributor,
        });
        Ok(())
    }

    pub fn update_xp(
        ctx: Context<UpdateXp>,
        xp_delta: u64,
    ) -> Result<()> {
        let leaderboard = &mut ctx.accounts.leaderboard;
        let contributor = &mut ctx.accounts.contributor;

        // Oracle-only update (matches вакансія requirements)
        require!(
            ctx.accounts.oracle.key() == leaderboard.oracle,
            RewardError::UnauthorizedOracle
        );

        leaderboard.total_xp = leaderboard.total_xp.checked_add(xp_delta).unwrap();
        contributor.xp = contributor.xp.checked_add(xp_delta).unwrap();

        Ok(())
    }

    pub fn finalize_epoch(ctx: Context<FinalizeEpoch>) -> Result<()> {
        let leaderboard = &mut ctx.accounts.leaderboard;
        require!(
            leaderboard.epoch_active && !leaderboard.epoch_finalized,
            RewardError::InvalidEpochState
        );

        leaderboard.epoch_active = false;
        leaderboard.epoch_finalized = true;

        // Calculate reward per XP (with precision)
        let reward_per_xp = leaderboard.reward_pool
            .checked_mul(REWARD_PRECISION)
            .unwrap()
            .checked_div(leaderboard.total_xp)
            .unwrap();
        leaderboard.reward_per_xp_stored = reward_per_xp;

        Ok(())
    }

    pub fn claim_rewards(ctx: Context<ClaimRewards>) -> Result<()> {
        let leaderboard = &ctx.accounts.leaderboard;
        let contributor = &mut ctx.accounts.contributor;

        require!(leaderboard.epoch_finalized, RewardError::EpochNotFinalized);
        require!(!contributor.reward_claimed, RewardError::AlreadyClaimed);

        let reward = contributor.xp
            .checked_mul(leaderboard.reward_per_xp_stored)
            .unwrap()
            .checked_div(REWARD_PRECISION)
            .unwrap();

        require!(reward > 0, RewardError::NoRewards);

        // Transfer SPL tokens from reward vault
        let seeds = &[
            b"reward_vault",
            leaderboard.key().as_ref(),
            &[ctx.accounts.reward_vault_bump],
        ];
        token::transfer(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.reward_vault.to_account_info(),
                    to: ctx.accounts.user_reward_ata.to_account_info(),
                    authority: ctx.accounts.reward_vault.to_account_info(),
                },
                &[&seeds[..]],
            ),
            reward,
        )?;

        contributor.reward_claimed = true;
        emit!(RewardClaimed {
            user: ctx.accounts.user.key(),
            epoch: leaderboard.current_epoch,
            amount: reward,
        });

        Ok(())
    }
}