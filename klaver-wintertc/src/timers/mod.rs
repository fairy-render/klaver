mod backend;
mod id;
mod module;
mod timers;

use klaver_core::throw_if;
use rquickjs::Ctx;

pub use self::{
    backend::{TimerBackend, TimingBackend},
    id::TimeId,
    module::TimeModule,
    timers::Timers,
};

pub fn set_backend<T: TimerBackend + 'static>(ctx: &Ctx<'_>, backend: T) -> rquickjs::Result<()> {
    throw_if!(ctx, ctx.store_userdata(TimingBackend::new(backend)));
    Ok(())
}

#[cfg(all(test, feature = "tokio", feature = "module"))]
mod tests {
    use klaver_vm::{Options, Vm};
    use rquickjs::CatchResultExt;

    use crate::TokioBackend;

    async fn build_vm() -> Vm {
        let vm = Options::default()
            .global::<crate::WinterTC>()
            .build()
            .await
            .unwrap();
        vm.async_with(async |ctx| {
            crate::set_backend(&ctx, TokioBackend).catch(&ctx)?;
            Ok(())
        })
        .await
        .unwrap();
        vm
    }

    /// Runs `body` as an `async` IIFE inside the VM.
    async fn run(body: &str) -> Result<(), klaver_vm::RuntimeError> {
        let vm = build_vm().await;
        let body = body.to_string();
        vm.async_with(async move |ctx| {
            let promise: rquickjs::Promise = ctx
                .eval(format!("(async () => {{\n{body}\n}})()"))
                .catch(&ctx)?;
            promise.into_future::<()>().await.catch(&ctx)?;
            Ok(())
        })
        .await
    }

    /// Regression test: `clearTimeout` right after `setTimeout`, before the timer's task had been
    /// polled, was lost (the task only listened for changes of the kill flag), so the callback
    /// still ran. An interval would have kept running forever.
    #[tokio::test]
    async fn clear_in_the_tick_of_set_cancels_the_timer() {
        run(r#"
            let fired = 0;
            const timeout = setTimeout(() => { fired++; }, 1);
            const interval = setInterval(() => { fired++; }, 1);
            clearTimeout(timeout);
            clearInterval(interval);
            await new Promise((resolve) => setTimeout(resolve, 50));
            if (fired !== 0) throw new Error(`cleared timers fired ${fired} times`);
        "#)
        .await
        .unwrap();
    }

    /// Regression test: a timer callback that throws used to hit `todo!("Exception")` in the
    /// executor and panic. The run now fails with the exception.
    #[tokio::test]
    async fn a_throwing_timer_fails_the_run_instead_of_panicking() {
        use klaver_runtime::{Context, Runner};

        struct Script;

        impl<'js> Runner<'js> for Script {
            type Output = ();

            async fn run(self, ctx: Context<'js>) -> rquickjs::Result<()> {
                let promise: rquickjs::Promise = ctx.eval(
                    r#"(async () => {
                        setTimeout(() => { throw new Error("timer boom"); }, 1);
                        await new Promise((resolve) => setTimeout(resolve, 2000));
                    })()"#,
                )?;
                promise.into_future::<()>().await
            }
        }

        let vm = build_vm().await;
        let error = vm.run(Script).await.expect_err("the run fails");
        assert!(error.to_string().contains("timer boom"), "{error}");
    }
}
