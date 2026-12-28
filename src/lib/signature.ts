// Signature mail « Me contacter sur Tchap », à coller dans sa messagerie.

/** Logo publié par Tchap, chargé par la messagerie du destinataire. */
export const TCHAP_LOGO = "https://www.tchap.gouv.fr/vector-icons/120.png";

const escape = (text: string) => text.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/**
 * HTML de la signature. Tableau et styles en ligne : la seule mise en forme
 * que toutes les messageries respectent. Accents en entités, pour les
 * messageries qui se trompent d’encodage au collage. Le tableau ne sert qu’à
 * la mise en page : `role="presentation"` l’annonce aux lecteurs d’écran
 * (RGAA 5.3).
 */
export function signatureHtml(permalink: string): string {
  const link = escape(permalink);
  return (
    '<table role="presentation" cellpadding="0" cellspacing="0" border="0" style="border-collapse:collapse;font-family:Arial,Helvetica,sans-serif;">' +
    "<tr>" +
    '<td style="padding:0 12px 0 0;vertical-align:middle;">' +
    `<a href="${link}"><img src="${TCHAP_LOGO}" width="40" height="40" alt="Tchap" style="display:block;border:0;"></a>` +
    "</td>" +
    '<td style="vertical-align:middle;">' +
    `<a href="${link}" style="color:#000091;font-size:14px;font-weight:bold;text-decoration:none;">Me contacter sur Tchap</a><br>` +
    '<span style="color:#3a3a3a;font-size:12px;">Messagerie instantan&eacute;e du secteur public</span>' +
    "</td>" +
    "</tr>" +
    "</table>"
  );
}

/** Version texte, pour les messageries qui refusent le HTML. */
export const signatureText = (permalink: string) => `Me contacter sur Tchap : ${permalink}`;
