import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

/** Real 404 — replaces the wildcard that silently rendered Overview (audit
 * §16.4). Offers suggestions instead of a dead end. */
export default function NotFoundPage() {
	const { t } = useTranslation();
	return (
		<div className="flex min-h-[50vh] flex-col items-center justify-center gap-3 text-center">
			<h1 className="m-0 text-5xl opacity-50">404</h1>
			<p className="m-0 text-sm text-muted-foreground">
				{t("notFound.message")}
			</p>
			<div className="mt-2 flex gap-2.5">
				<Link
					to="/"
					className="rounded-lg bg-primary px-4 py-2 text-[0.813rem] text-primary-foreground no-underline"
				>
					{t("notFound.goChat")}
				</Link>
				<Link
					to="/overview"
					className="rounded-lg border border-border bg-card px-4 py-2 text-[0.813rem] text-inherit no-underline"
				>
					{t("notFound.status")}
				</Link>
			</div>
		</div>
	);
}
