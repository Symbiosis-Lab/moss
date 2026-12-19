/**
 * Save feedback utility for settings inputs.
 *
 * Shows a "Saved" feedback span next to an input after a successful save.
 * The feedback fades out after 2s and is removed after 2.5s.
 *
 * Usage: Call showSaveFeedback(container) where container is the parent
 * element of the input (e.g., .moss-field).
 */

/**
 * Show a "Saved" feedback message in the given container.
 *
 * Looks for an existing .moss-input-feedback element in the container
 * and reuses it, or creates a new one. The feedback shows immediately,
 * then fades after 2s and is removed after 2.5s.
 */
export function showSaveFeedback(container: HTMLElement): void {
  // Remove any existing feedback first
  const existing = container.querySelector('.moss-input-feedback');
  if (existing) {
    existing.remove();
  }

  // Create feedback span
  const feedback = document.createElement('span');
  feedback.className = 'moss-input-feedback moss-input-feedback--success';
  feedback.textContent = 'Saved';
  container.appendChild(feedback);

  // After 2s, add fade-out class
  const fadeTimer = setTimeout(() => {
    feedback.classList.add('moss-input-feedback--fade-out');
  }, 2000);

  // After 2.5s, remove the element
  const removeTimer = setTimeout(() => {
    if (feedback.parentNode) {
      feedback.remove();
    }
  }, 2500);

  // Store timers on the element so they can be cleaned up if needed
  (feedback as HTMLElement & { _fadeTimer?: ReturnType<typeof setTimeout>; _removeTimer?: ReturnType<typeof setTimeout> })._fadeTimer = fadeTimer;
  (feedback as HTMLElement & { _removeTimer?: ReturnType<typeof setTimeout> })._removeTimer = removeTimer;
}
