//! iPhone : notifications sans passerelle de push. De temps en temps, iOS
//! réveille l'app en arrière-plan. Elle se synchronise alors quelques
//! secondes et signale les nouveaux messages par des notifications locales,
//! comme au premier plan (`notifications.rs`). Le moment des réveils dépend
//! d'iOS seul : parfois plusieurs heures. Une app fermée de force n'est plus
//! réveillée.

use std::ffi::CString;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, msg_send};
use tauri::{AppHandle, Manager};

use crate::matrix::MatrixService;

/// Aussi déclaré dans `Info.ios.plist` (`BGTaskSchedulerPermittedIdentifiers`).
const TASK_ID: &str = "fr.gouv.social.alpaga.actualisation";
/// Délai minimal demandé à iOS entre deux réveils ; c'est iOS qui décide.
const EVERY_SECS: f64 = 15.0 * 60.0;

/// Tâche d'arrière-plan d'iOS, déclarée finie une seule fois.
struct Task {
    task: Retained<AnyObject>,
    done: AtomicBool,
}

// SAFETY : une BGTask peut être déclarée finie depuis n'importe quel fil.
unsafe impl Send for Task {}
unsafe impl Sync for Task {}

impl Task {
    fn finish(&self, success: bool) {
        if !self.done.swap(true, Ordering::SeqCst) {
            // SAFETY : méthode de BGTask, appelée une seule fois.
            let _: () = unsafe { msg_send![&*self.task, setTaskCompletedWithSuccess: Bool::new(success)] };
        }
    }
}

/// Déclare la tâche de réveil. iOS ne l'accepte que pendant le lancement de
/// l'app : à appeler depuis `setup`.
pub fn register(app: &AppHandle) {
    let Some(scheduler) = scheduler() else {
        tracing::warn!("réveils en arrière-plan indisponibles");
        return;
    };
    let app = app.clone();
    let handler = RcBlock::new(move |task: *mut AnyObject| {
        // SAFETY : iOS passe une BGAppRefreshTask valide, retenue ici.
        if let Some(task) = unsafe { Retained::retain(task) } {
            run(&app, Task { task, done: AtomicBool::new(false) });
        }
    });
    let registered = autoreleasepool(|_| {
        // Pas de file : iOS appelle le bloc sur une file d'arrière-plan.
        let queue: *mut AnyObject = std::ptr::null_mut();
        // SAFETY : méthode de BGTaskScheduler ; iOS copie le bloc.
        let done: Bool = unsafe {
            msg_send![scheduler, registerForTaskWithIdentifier: ns_string(TASK_ID), usingQueue: queue, launchHandler: &*handler]
        };
        done.as_bool()
    });
    if registered {
        schedule();
    } else {
        tracing::warn!("réveils en arrière-plan non déclarés");
    }
}

/// Appelle `opened` chaque fois que l'app devient active devant l'agent, jamais
/// pour un réveil en arrière-plan. L'événement de la fenêtre ne suffit pas : au
/// lancement, iOS l'envoie avant que Tauri connaisse la fenêtre (#1187). À
/// appeler depuis `setup`, avant de l'ouvrir.
pub fn on_active(opened: impl Fn() + 'static) {
    #[link(name = "UIKit", kind = "framework")]
    unsafe extern "C" {
        static UIApplicationDidBecomeActiveNotification: *mut AnyObject;
    }
    let block = RcBlock::new(move |_: *mut AnyObject| opened());
    let nothing: *mut AnyObject = std::ptr::null_mut();
    // SAFETY : nom de notification d'UIKit, toujours valide. iOS copie le bloc et le
    // garde jusqu'à la fin de l'app ; sans file, il l'appelle sur le fil principal.
    unsafe {
        let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
        let _: *mut AnyObject = msg_send![
            center,
            addObserverForName: UIApplicationDidBecomeActiveNotification,
            object: nothing,
            queue: nothing,
            usingBlock: &*block
        ];
    }
}

/// Demande le prochain réveil, au plus tôt dans un quart d'heure.
pub fn schedule() {
    let (Some(scheduler), Some(request_class)) = (scheduler(), AnyClass::get(c"BGAppRefreshTaskRequest")) else {
        return;
    };
    autoreleasepool(|_| {
        // SAFETY : alloc puis init rendent un objet retenu (+1), relâché à la
        // fin du bloc ; les autres méthodes sont celles de BackgroundTasks.
        unsafe {
            let request: *mut AnyObject = msg_send![request_class, alloc];
            let request: *mut AnyObject = msg_send![request, initWithIdentifier: ns_string(TASK_ID)];
            let Some(request) = Retained::from_raw(request) else { return };
            let date: *mut AnyObject = msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: EVERY_SECS];
            let _: () = msg_send![&*request, setEarliestBeginDate: date];
            let mut error: *mut AnyObject = std::ptr::null_mut();
            let submitted: Bool = msg_send![scheduler, submitTaskRequest: &*request, error: &mut error];
            if !submitted.as_bool() {
                let code: isize = if error.is_null() { -1 } else { msg_send![error, code] };
                // Simulateur : code 1, iOS n'y réveille pas les apps.
                tracing::warn!(code, "réveil en arrière-plan non programmé");
            }
        }
    });
}

/// Réveil : quelques secondes de synchronisation, puis la tâche est finie.
fn run(app: &AppHandle, task: Task) {
    let task = Arc::new(task);
    // Au bout du temps accordé, iOS reprend la main : tâche finie sans succès.
    let expire = RcBlock::new({
        let task = task.clone();
        move || task.finish(false)
    });
    // SAFETY : méthode de BGTask ; iOS copie le bloc.
    let _: () = unsafe { msg_send![&*task.task, setExpirationHandler: &*expire] };
    // Le réveil suivant, quoi qu'il arrive à celui-ci.
    schedule();
    let Some(service) = app.try_state::<Arc<MatrixService>>().map(|service| service.inner().clone()) else {
        task.finish(false);
        return;
    };
    tauri::async_runtime::spawn(async move {
        service.catch_up().await;
        task.finish(true);
    });
}

fn scheduler() -> Option<*mut AnyObject> {
    let class = AnyClass::get(c"BGTaskScheduler")?;
    // SAFETY : instance partagée, toujours valide.
    let scheduler: *mut AnyObject = unsafe { msg_send![class, sharedScheduler] };
    (!scheduler.is_null()).then_some(scheduler)
}

/// Chaîne Objective-C autolibérée : à utiliser dans un `autoreleasepool`.
fn ns_string(text: &str) -> *mut AnyObject {
    let text = CString::new(text).unwrap_or_default();
    // SAFETY : chaîne UTF-8 terminée par un octet nul.
    unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
}
